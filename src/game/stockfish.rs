use std::{
    borrow::Cow,
    collections::VecDeque,
    fs::{self, File},
    io::{BufRead, BufReader, Write},
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{self, ChildStdin, Stdio},
    str::FromStr,
    time::Duration,
};

use bevy::{prelude::*, tasks::IoTaskPool};
use crossbeam_channel::{Receiver, TryRecvError, unbounded};
use shakmaty::Position as _;

use crate::game::eval_bar::EvaluationUpdate;

use super::{
    LoadGame,
    board::{BoardState, MovePiece, MovePieceCompleted, PieceColor, Square},
};

const STOCKFISH_EXECUTABLE: &[u8] =
    include_bytes!("../../target/stockfish/Stockfish-sf_15/src/stockfish");

pub struct StockfishPlugin;

impl Plugin for StockfishPlugin {
    fn build(&self, app: &mut App) {
        // Resources
        #[cfg(feature = "debug-inspector")]
        app.init_resource::<SfCommunications>();
        app.init_resource::<SfProtocol>();
        app.init_resource::<StockfishPlayerColor>();
        // Observers
        app.add_observer(analyze_position_on_move_piece_completed);
        app.add_observer(set_stockfish_player_color_on_load_game);
        // Systems
        app.add_systems(PostStartup, initialize_stockfish);
        app.add_systems(PostUpdate, stockfish_update);
    }
}

// ======================================================================
// Commands

#[derive(Clone, Debug, PartialEq, Event)]
#[allow(dead_code)]
pub enum SfCommand {
    Uci,
    IsReady,
    UciNewGame,
    Position(String), // FEN
    Go,
    Sleep(u32), // milliseconds
    Stop,
    Eval,
    #[cfg(feature = "debug-inspector")]
    Custom(String),
}

impl SfCommand {
    pub fn to_str(&self) -> Cow<'_, str> {
        match self {
            Self::Uci => Cow::Borrowed("uci\n"),
            Self::IsReady => Cow::Borrowed("isready\n"),
            Self::UciNewGame => Cow::Borrowed("ucinewgame\n"),
            Self::Position(fen) => Cow::Owned(format!("position fen {fen}\n")),
            Self::Go => Cow::Borrowed("go infinite\n"),
            Self::Sleep(_) => Cow::Borrowed(""),
            Self::Stop => Cow::Borrowed("stop\n"),
            Self::Eval => Cow::Borrowed("eval\n"),
            #[cfg(feature = "debug-inspector")]
            Self::Custom(s) => Cow::Borrowed(s.as_str()),
        }
    }

    fn to_bytes(&self) -> Cow<'_, [u8]> {
        match self.to_str() {
            Cow::Borrowed(s) => Cow::Borrowed(s.as_bytes()),
            Cow::Owned(s) => Cow::Owned(s.into_bytes()),
        }
    }
}

// ======================================================================
// Process

/// The Stockfish process: the way to send it a command, and the responses that it has sent.
#[derive(Resource)]
pub struct Stockfish {
    stdin: ChildStdin,
    response: Receiver<String>,
}

impl Stockfish {
    fn new(stdin: ChildStdin, response: Receiver<String>) -> Self {
        Self { stdin, response }
    }

    fn write_cmd(&mut self, command: SfCommand) {
        let cmd_bytes = command.to_bytes();
        self.stdin.write_all(&cmd_bytes).expect("write command to stockfish stdin");
    }

    fn iter_responses(&self) -> impl Iterator<Item = String> + '_ {
        SfResponseIter(&self.response)
    }
}

struct SfResponseIter<'r>(&'r Receiver<String>);

impl Iterator for SfResponseIter<'_> {
    type Item = String;

    fn next(&mut self) -> Option<Self::Item> {
        match self.0.try_recv() {
            Ok(line) => Some(line),
            Err(TryRecvError::Empty) => None,
            Err(err) => {
                error!("{err}");
                panic!();
            }
        }
    }
}

fn initialize_stockfish(mut commands: Commands, mut protocol: ResMut<SfProtocol>) {
    let stockfish_p = ensure_stockfish_executable();

    #[allow(clippy::zombie_processes)]
    let mut proc = process::Command::new(stockfish_p)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start stockfish");

    let stdin = proc.stdin.take().expect("get handle to stockfish stdin");
    let stdout = proc.stdout.take().expect("get handle to stockfish stdout");

    let task_pool = IoTaskPool::get();
    let (response_tx, response_rx) = unbounded::<String>();

    // Read responses from proc stdout
    let task = async move {
        let mut reader = BufReader::new(stdout);
        let mut line = String::with_capacity(1000);
        while let Ok(count) = reader.read_line(&mut line) {
            if count == 0 {
                break;
            }
            let Ok(()) = response_tx.send(line.trim().to_string()) else { return };
            line.clear();
        }
    };
    task_pool.spawn(task).detach();

    commands.insert_resource(Stockfish::new(stdin, response_rx));

    protocol.extend_cmds([SfCommand::Uci, SfCommand::UciNewGame, SfCommand::IsReady]);
}

fn ensure_stockfish_executable() -> PathBuf {
    let mut config_d = dirs::config_local_dir().expect("get local config dir");
    config_d.push("gambit");

    if !config_d.exists() {
        trace!(path = %config_d.display(), "Create config dir");
        fs::create_dir_all(&config_d).expect("create config dir");
    } else if !config_d.is_dir() {
        error!(path = %config_d.display(), "Path for config directory must be a directory");
        panic!();
    }

    let mut stockfish_p = config_d;
    stockfish_p.push("stockfish");

    if stockfish_p.exists() {
        if !stockfish_p.is_file() {
            error!(path = %stockfish_p.display(), "Path for stockfish executable must be a file");
        }
    } else {
        trace!(path = %stockfish_p.display(), "Create stockfish executable");

        let mut f = File::options()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&stockfish_p)
            .expect("create file for stockfish executable");

        f.write_all(STOCKFISH_EXECUTABLE).expect("write to temp file");
        let mut perms = f.metadata().expect("get temp file metadata").permissions();
        perms.set_mode(0o700);
        f.set_permissions(perms).expect("set temp file permissions");
    }

    stockfish_p
}

// ======================================================================
// Communications Log

/// The commands that were sent to Stockfish and the responses that it has sent, in order. The debug
/// inspector shows them.
#[cfg(feature = "debug-inspector")]
#[derive(Deref, DerefMut, Resource)]
pub struct SfCommunications(Vec<SfMessage>);

#[cfg(feature = "debug-inspector")]
impl Default for SfCommunications {
    fn default() -> Self {
        Self(Vec::with_capacity(4000))
    }
}

#[cfg(feature = "debug-inspector")]
pub enum SfMessage {
    Command(SfCommand),
    Response(String),
}

// ======================================================================
// Protocol

/// The conversation of the game with Stockfish: the commands that are still to be sent, and the
/// response that the last sent command waits for.
///
/// The commands are sent in order. A command that Stockfish answers makes the conversation wait for
/// the response before the next command is sent, and `SfCommand::Sleep` makes it sleep first.
#[derive(Resource, Default)]
pub struct SfProtocol {
    state: SfState,
    command_queue: VecDeque<SfCommand>,
    /// The responses of Stockfish that no wait has looked at, in the order that they arrived.
    responses: VecDeque<String>,
    sleep_timer: Option<Timer>,
}

impl SfProtocol {
    #[cfg(any(test, feature = "debug-inspector"))]
    pub fn push_cmd(&mut self, command: SfCommand) {
        self.command_queue.push_back(command);
    }

    pub fn extend_cmds(&mut self, commands: impl IntoIterator<Item = SfCommand>) {
        self.command_queue.extend(commands);
    }

    /// Advance the sleep by the given time, and end it once its time has passed.
    fn tick(&mut self, delta: Duration) {
        if let Some(sleep_timer) = &mut self.sleep_timer {
            sleep_timer.tick(delta);
            if sleep_timer.just_finished() {
                self.sleep_timer = None;
            }
        }
    }

    /// Return whether the conversation sleeps.
    fn is_sleeping(&self) -> bool {
        self.sleep_timer.is_some()
    }

    /// Take the given responses of Stockfish, in the order that they arrived.
    fn receive(&mut self, responses: impl IntoIterator<Item = String>) {
        self.responses.extend(responses);
    }

    /// Continue the conversation, and return what the game does for it, in order.
    ///
    /// End the wait for a response once the response is among the received ones, and return what it
    /// holds. Then send the next commands, up to the first that Stockfish answers or the first
    /// sleep. Do nothing while the conversation sleeps or the response has not been received.
    fn advance(&mut self) -> Vec<SfOutput> {
        let mut outputs = Vec::new();

        if self.is_sleeping() {
            return outputs;
        }

        if self.state != SfState::Idle {
            let Some(response) = self.pop_awaited_response() else { return outputs };
            trace!(response = response.as_str(), "Stockfish");

            match self.state {
                SfState::WaitingFinishSearch => {
                    let (from_sq, to_sq) = parse_bestmove(&response).unwrap_or_else(|| {
                        panic!("Invalid `bestmove` response from Stockfish: {response}")
                    });
                    outputs.push(SfOutput::BestMove { from_sq, to_sq });
                }
                SfState::WaitingEval => match parse_final_evaluation(&response) {
                    Some(value) => outputs.push(SfOutput::Evaluation(value)),
                    None => {
                        let response = response.as_str();
                        warn!(response, "Unexpected response from Stockfish to `eval`");
                    }
                },
                SfState::Idle | SfState::WaitingUci | SfState::WaitingReady => {}
            }

            self.state = SfState::Idle;
        }

        while let Some(command) = self.command_queue.pop_front() {
            trace!(?command, "Stockfish");
            match command {
                SfCommand::Sleep(ms) => {
                    let sleep_timer = Timer::from_seconds(ms as f32 / 1000.0, TimerMode::Once);
                    self.sleep_timer = Some(sleep_timer);
                    break;
                }
                SfCommand::Uci => {
                    self.state = SfState::WaitingUci;
                    outputs.push(SfOutput::Send(command));
                    break;
                }
                SfCommand::IsReady => {
                    self.state = SfState::WaitingReady;
                    outputs.push(SfOutput::Send(command));
                    break;
                }
                SfCommand::Stop => {
                    self.state = SfState::WaitingFinishSearch;
                    outputs.push(SfOutput::Send(command));
                    break;
                }
                SfCommand::Eval => {
                    self.state = SfState::WaitingEval;
                    outputs.push(SfOutput::Send(command));
                    break;
                }
                _ => outputs.push(SfOutput::Send(command)),
            }
        }

        outputs
    }

    /// Remove the received responses up to the one that the state waits for, and return that
    /// response. Remove all of them and return `None` when it is not among them.
    fn pop_awaited_response(&mut self) -> Option<String> {
        while let Some(response) = self.responses.pop_front() {
            if self.state.awaits(&response) {
                return Some(response);
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SfState {
    #[default]
    Idle,
    WaitingUci,
    WaitingReady,
    WaitingFinishSearch,
    WaitingEval,
}

impl SfState {
    /// Return whether the given response of Stockfish is the one that the state waits for.
    fn awaits(self, response: &str) -> bool {
        match self {
            Self::Idle => false,
            Self::WaitingUci => response == "uciok",
            Self::WaitingReady => response == "readyok",
            Self::WaitingFinishSearch => response.starts_with("bestmove"),
            Self::WaitingEval => response.starts_with("Final evaluation"),
        }
    }
}

/// What the game does for the conversation with Stockfish.
#[derive(Debug, PartialEq)]
enum SfOutput {
    /// Send the command to Stockfish.
    Send(SfCommand),
    /// Make the move that Stockfish has chosen.
    BestMove { from_sq: Square, to_sq: Square },
    /// Show the evaluation of the position by Stockfish.
    Evaluation(f32),
}

/// Parse the squares of the move in the given `bestmove` response of Stockfish.
///
/// Return the square that the move is from and the square that it is to, without the piece type of
/// a promotion. Return `None` when the response has no move, or when its move does not start with
/// two squares.
fn parse_bestmove(response: &str) -> Option<(Square, Square)> {
    let mov = response.split(' ').nth(1)?;
    let from_sq = Square::from_str(mov.get(0..2)?).ok()?;
    let to_sq = Square::from_str(mov.get(2..4)?).ok()?;
    Some((from_sq, to_sq))
}

/// Parse the evaluation in the given `Final evaluation` response of Stockfish.
///
/// Return the evaluation in pawns, from the side of white. Return `None` when the response has no
/// evaluation.
fn parse_final_evaluation(response: &str) -> Option<f32> {
    response.split_whitespace().nth(2)?.parse().ok()
}

// ======================================================================
// Update

fn stockfish_update(
    mut commands: Commands,
    time: Res<Time>,
    #[cfg(feature = "debug-inspector")] mut sf_comms: ResMut<SfCommunications>,
    mut stockfish: ResMut<Stockfish>,
    mut protocol: ResMut<SfProtocol>,
    mut eval_bar_writer: MessageWriter<EvaluationUpdate>,
) {
    // The responses of Stockfish stay unread while the conversation sleeps
    protocol.tick(time.delta());
    if protocol.is_sleeping() {
        return;
    }

    let responses: Vec<_> = stockfish.iter_responses().collect();
    #[cfg(feature = "debug-inspector")]
    sf_comms.extend(responses.iter().cloned().map(SfMessage::Response));
    protocol.receive(responses);

    for output in protocol.advance() {
        match output {
            SfOutput::Send(command) => {
                #[cfg(feature = "debug-inspector")]
                sf_comms.push(SfMessage::Command(command.clone()));
                stockfish.write_cmd(command);
            }
            SfOutput::BestMove { from_sq, to_sq } => {
                commands.trigger(MovePiece::new(from_sq, to_sq, None, true));
            }
            SfOutput::Evaluation(value) => {
                eval_bar_writer.write(EvaluationUpdate(value));
            }
        }
    }
}

// ======================================================================
// Requests

/// Ask Stockfish for the evaluation of the position on the board, and for its move when Stockfish
/// is to move. Run when a move has been made.
///
/// Send the position once, then ask for the evaluation, then start the search. One observer does
/// all of it because the observers of an event run in no fixed order. Without the
/// `stockfish-player` feature Stockfish is never to move.
fn analyze_position_on_move_piece_completed(
    _move_piece_completed: On<MovePieceCompleted>,
    board_state: Res<BoardState>,
    #[cfg(feature = "stockfish-player")] sf_color: Res<StockfishPlayerColor>,
    mut protocol: ResMut<SfProtocol>,
) {
    protocol.extend_cmds([SfCommand::Position(board_state.fen()), SfCommand::Eval]);

    #[cfg(feature = "stockfish-player")]
    if is_stockfish_to_move(&board_state, sf_color.0) {
        protocol.extend_cmds([SfCommand::Go, SfCommand::Sleep(2500), SfCommand::Stop]);
    }
}

// ======================================================================
// Stockfish Player

#[derive(Resource)]
struct StockfishPlayerColor(PieceColor);

impl Default for StockfishPlayerColor {
    fn default() -> Self {
        Self(PieceColor::WHITE)
    }
}

fn set_stockfish_player_color_on_load_game(
    load_game: On<LoadGame>,
    mut player_color: ResMut<StockfishPlayerColor>,
) {
    let primary_color = PieceColor(load_game.board.turn());
    player_color.0 = !primary_color;
}

/// Return whether Stockfish, which plays the given color, is to move in the given board state.
///
/// Nobody is to move once the game is over.
#[cfg(feature = "stockfish-player")]
fn is_stockfish_to_move(board_state: &BoardState, sf_color: PieceColor) -> bool {
    board_state.side_to_move() == sf_color && board_state.game_over().is_none()
}

// ======================================================================
// Tests

#[cfg(test)]
mod tests {
    use super::*;

    mod sf_protocol {
        use super::*;

        #[test]
        fn sends_nothing_without_commands() {
            let mut protocol = SfProtocol::default();

            assert_eq!(Vec::<SfOutput>::new(), protocol.advance());
        }

        #[test]
        fn sends_commands_in_order() {
            let mut protocol = SfProtocol::default();
            protocol.push_cmd(SfCommand::UciNewGame);
            protocol.extend_cmds([
                SfCommand::Position("8/8/8/8/8/8/8/8 w - - 0 1".into()),
                SfCommand::Go,
            ]);

            let expected = vec![
                SfOutput::Send(SfCommand::UciNewGame),
                SfOutput::Send(SfCommand::Position("8/8/8/8/8/8/8/8 w - - 0 1".into())),
                SfOutput::Send(SfCommand::Go),
            ];
            assert_eq!(expected, protocol.advance());
        }

        #[test]
        fn stops_sending_at_command_that_stockfish_answers() {
            let mut protocol = SfProtocol::default();
            protocol.extend_cmds([SfCommand::Uci, SfCommand::UciNewGame]);

            assert_eq!(vec![SfOutput::Send(SfCommand::Uci)], protocol.advance());
            assert_eq!(Vec::<SfOutput>::new(), protocol.advance());
        }

        #[test]
        fn continues_sending_after_awaited_response() {
            let mut protocol = SfProtocol::default();
            protocol.extend_cmds([SfCommand::Uci, SfCommand::UciNewGame, SfCommand::IsReady]);
            protocol.advance();

            protocol.receive(["id name Stockfish 15".to_string(), "uciok".to_string()]);

            let expected =
                vec![SfOutput::Send(SfCommand::UciNewGame), SfOutput::Send(SfCommand::IsReady)];
            assert_eq!(expected, protocol.advance());
        }

        #[test]
        fn waits_for_response_to_each_command_that_stockfish_answers() {
            // Each case holds:
            // 1. A label.
            // 2. The command that Stockfish answers.
            // 3. A response that does not answer the command.
            // 4. The response that answers the command.
            let cases = [
                ("uci", SfCommand::Uci, "readyok", "uciok"),
                ("isready", SfCommand::IsReady, "uciok", "readyok"),
                ("stop", SfCommand::Stop, "info depth 20 pv e7e5", "bestmove e7e5 ponder g1f3"),
                (
                    "eval",
                    SfCommand::Eval,
                    "NNUE evaluation        +0.31 (white side)",
                    "Final evaluation       +0.28 (white side)",
                ),
            ];

            for (case, command, other_response, response) in cases {
                let mut protocol = SfProtocol::default();
                protocol.extend_cmds([command, SfCommand::Go]);
                protocol.advance();

                protocol.receive([other_response.to_string()]);
                assert_eq!(Vec::<SfOutput>::new(), protocol.advance(), "case: {case}");

                protocol.receive([response.to_string()]);
                let outputs = protocol.advance();
                assert_eq!(Some(&SfOutput::Send(SfCommand::Go)), outputs.last(), "case: {case}");
            }
        }

        #[test]
        fn finds_response_that_arrives_after_advance_that_found_none() {
            // Bug reproduction:
            // - Wait for a response of Stockfish before it has arrived
            // - The response arrives
            // - The response is skipped, so the wait for it never ends

            let mut protocol = SfProtocol::default();
            protocol.extend_cmds([SfCommand::IsReady, SfCommand::Go]);
            protocol.advance();
            assert_eq!(Vec::<SfOutput>::new(), protocol.advance());

            protocol.receive(["readyok".to_string()]);

            assert_eq!(vec![SfOutput::Send(SfCommand::Go)], protocol.advance());
        }

        #[test]
        fn returns_best_move_of_search() {
            let mut protocol = SfProtocol::default();
            protocol.push_cmd(SfCommand::Stop);
            protocol.advance();

            protocol.receive(["bestmove e7e5 ponder g1f3".to_string()]);

            let expected = vec![SfOutput::BestMove { from_sq: Square::E7, to_sq: Square::E5 }];
            assert_eq!(expected, protocol.advance());
        }

        #[test]
        #[should_panic(expected = "Invalid `bestmove` response from Stockfish: bestmove (none)")]
        fn panics_on_best_move_without_move() {
            let mut protocol = SfProtocol::default();
            protocol.push_cmd(SfCommand::Stop);
            protocol.advance();

            protocol.receive(["bestmove (none)".to_string()]);

            protocol.advance();
        }

        #[test]
        fn returns_evaluation() {
            let mut protocol = SfProtocol::default();
            protocol.push_cmd(SfCommand::Eval);
            protocol.advance();

            let response =
                "Final evaluation       +0.28 (white side) [with scaled NNUE, hybrid, ...]";
            protocol.receive([response.to_string()]);

            assert_eq!(vec![SfOutput::Evaluation(0.28)], protocol.advance());
        }

        #[test]
        fn returns_no_evaluation_for_position_in_check() {
            let mut protocol = SfProtocol::default();
            protocol.extend_cmds([SfCommand::Eval, SfCommand::Go]);
            protocol.advance();

            protocol.receive(["Final evaluation: none (in check)".to_string()]);

            // The wait ends without an evaluation.
            assert_eq!(vec![SfOutput::Send(SfCommand::Go)], protocol.advance());
        }

        #[test]
        fn sleeps_at_sleep_command() {
            let mut protocol = SfProtocol::default();
            protocol.extend_cmds([SfCommand::Go, SfCommand::Sleep(2500), SfCommand::Stop]);

            assert_eq!(vec![SfOutput::Send(SfCommand::Go)], protocol.advance());
            assert!(protocol.is_sleeping());
            assert_eq!(Vec::<SfOutput>::new(), protocol.advance());
        }

        #[test]
        fn stays_asleep_before_time_of_sleep_has_passed() {
            let mut protocol = SfProtocol::default();
            protocol.extend_cmds([SfCommand::Sleep(2500), SfCommand::Stop]);
            protocol.advance();

            protocol.tick(Duration::from_millis(2499));

            assert!(protocol.is_sleeping());
            assert_eq!(Vec::<SfOutput>::new(), protocol.advance());
        }

        #[test]
        fn continues_sending_after_time_of_sleep_has_passed() {
            let mut protocol = SfProtocol::default();
            protocol.extend_cmds([SfCommand::Sleep(2500), SfCommand::Stop]);
            protocol.advance();

            protocol.tick(Duration::from_millis(2500));

            assert!(!protocol.is_sleeping());
            assert_eq!(vec![SfOutput::Send(SfCommand::Stop)], protocol.advance());
        }
    }

    mod parse_bestmove {
        use super::*;

        #[test]
        fn parses_squares_of_move() {
            let actual = parse_bestmove("bestmove a2a3");
            assert_eq!(Some((Square::A2, Square::A3)), actual);
        }

        #[test]
        fn parses_squares_of_move_before_ponder_move() {
            let actual = parse_bestmove("bestmove e1g1 ponder e8e7");
            assert_eq!(Some((Square::E1, Square::G1)), actual);
        }

        #[test]
        fn parses_squares_of_promotion() {
            let actual = parse_bestmove("bestmove a7a8q ponder a1b2");
            assert_eq!(Some((Square::A7, Square::A8)), actual);
        }

        #[test]
        fn rejects_response_for_position_without_legal_move() {
            let actual = parse_bestmove("bestmove (none)");
            assert_eq!(None, actual);
        }

        #[test]
        fn rejects_response_without_move() {
            let actual = parse_bestmove("bestmove");
            assert_eq!(None, actual);
        }

        #[test]
        fn rejects_move_with_one_square() {
            let actual = parse_bestmove("bestmove e2");
            assert_eq!(None, actual);
        }

        #[test]
        fn rejects_move_with_invalid_square() {
            let actual = parse_bestmove("bestmove e2e9");
            assert_eq!(None, actual);
        }
    }

    mod parse_final_evaluation {
        use super::*;

        #[test]
        fn parses_evaluation_in_favor_of_white() {
            let response =
                "Final evaluation       +0.28 (white side) [with scaled NNUE, hybrid, ...]";
            let actual = parse_final_evaluation(response);
            assert_eq!(Some(0.28), actual);
        }

        #[test]
        fn parses_evaluation_in_favor_of_black() {
            let response =
                "Final evaluation       -8.70 (white side) [with scaled NNUE, hybrid, ...]";
            let actual = parse_final_evaluation(response);
            assert_eq!(Some(-8.7), actual);
        }

        #[test]
        fn rejects_response_for_position_in_check() {
            let actual = parse_final_evaluation("Final evaluation: none (in check)");
            assert_eq!(None, actual);
        }

        #[test]
        fn rejects_response_without_evaluation() {
            let actual = parse_final_evaluation("Final evaluation");
            assert_eq!(None, actual);
        }
    }

    mod analyze_position_on_move_piece_completed {
        use crate::{
            game::{board::parse_board, menu::GameMenuLogicPlugin, ui::GameUiPlugin},
            utils::GameTestPlugin,
        };

        use super::*;

        /// Build an app with the game UI and the observer, where Stockfish plays the given color,
        /// and load the board of the given FEN.
        fn build_app(fen: &str, sf_color: PieceColor) -> App {
            let mut app = App::new();
            app.add_plugins(GameTestPlugin);
            app.add_plugins(GameMenuLogicPlugin);
            app.add_plugins(GameUiPlugin);
            app.init_resource::<SfProtocol>();
            app.insert_resource(StockfishPlayerColor(sf_color));
            app.add_observer(analyze_position_on_move_piece_completed);
            app.update();
            app.world_mut().trigger(LoadGame::in_game(parse_board(fen).unwrap()));
            app.update();
            app
        }

        #[test]
        fn sends_position_of_board_before_eval() {
            // Bug reproduction:
            // - Make a move
            // - `eval` is sent to Stockfish without the position of the board
            // - The eval bar shows the evaluation of the position that Stockfish was sent last, or
            //   of the start position when it was sent none

            let mut app = build_app("4k3/8/8/8/8/8/8/3QK3 w - - 0 1", PieceColor::WHITE);

            app.world_mut().trigger(MovePiece::new(Square::D1, Square::D4, None, false));
            app.update();

            let mut protocol = app.world_mut().resource_mut::<SfProtocol>();
            let position = SfCommand::Position("4k3/8/8/8/3Q4/8/8/4K3 b - - 1 1".to_string());
            assert_eq!(
                vec![SfOutput::Send(position), SfOutput::Send(SfCommand::Eval)],
                protocol.advance(),
            );
        }

        #[cfg(feature = "stockfish-player")]
        #[test]
        fn starts_search_after_eval_on_turn_of_stockfish() {
            let mut app = build_app("4k3/8/8/8/8/8/8/3QK3 w - - 0 1", PieceColor::BLACK);

            app.world_mut().trigger(MovePiece::new(Square::D1, Square::D4, None, false));
            app.update();

            let protocol = app.world().resource::<SfProtocol>();
            let expected = VecDeque::from([
                SfCommand::Position("4k3/8/8/8/3Q4/8/8/4K3 b - - 1 1".to_string()),
                SfCommand::Eval,
                SfCommand::Go,
                SfCommand::Sleep(2500),
                SfCommand::Stop,
            ]);
            assert_eq!(expected, protocol.command_queue);
        }

        #[cfg(feature = "stockfish-player")]
        #[test]
        fn starts_no_search_on_turn_of_other_player() {
            let mut app = build_app("4k3/8/8/8/8/8/8/3QK3 w - - 0 1", PieceColor::WHITE);

            app.world_mut().trigger(MovePiece::new(Square::D1, Square::D4, None, false));
            app.update();

            let protocol = app.world().resource::<SfProtocol>();
            let expected = VecDeque::from([
                SfCommand::Position("4k3/8/8/8/3Q4/8/8/4K3 b - - 1 1".to_string()),
                SfCommand::Eval,
            ]);
            assert_eq!(expected, protocol.command_queue);
        }
    }

    #[cfg(feature = "stockfish-player")]
    mod is_stockfish_to_move {
        use crate::game::board::parse_board;

        use super::*;

        #[test]
        fn true_on_turn_of_stockfish() {
            let board = parse_board("4k3/8/8/8/8/8/8/R3K3 b - - 0 1").unwrap();
            let board_state = BoardState::new(board);

            assert!(is_stockfish_to_move(&board_state, PieceColor::BLACK));
        }

        #[test]
        fn false_on_turn_of_other_player() {
            let board = parse_board("4k3/8/8/8/8/8/8/R3K3 w - - 0 1").unwrap();
            let board_state = BoardState::new(board);

            assert!(!is_stockfish_to_move(&board_state, PieceColor::BLACK));
        }

        #[test]
        fn false_when_stockfish_is_checkmated() {
            // Bug reproduction:
            // - Checkmate Stockfish
            // - Stockfish is asked for its move and answers `bestmove (none)`
            // - The game panics, because the response has no move

            // The queen on `g7` mates the black king.
            let board = parse_board("7k/6Q1/6K1/8/8/8/8/8 b - - 1 1").unwrap();
            let board_state = BoardState::new(board);

            assert!(!is_stockfish_to_move(&board_state, PieceColor::BLACK));
        }

        #[test]
        fn false_when_stockfish_is_stalemated() {
            // The queen on `f7` leaves the black king no move.
            let board = parse_board("7k/5Q2/6K1/8/8/8/8/8 b - - 1 1").unwrap();
            let board_state = BoardState::new(board);

            assert!(!is_stockfish_to_move(&board_state, PieceColor::BLACK));
        }

        #[test]
        fn false_after_fifty_move_draw() {
            // The halfmove clock has reached 100, which is fifty moves by each player.
            let board = parse_board("4k3/8/8/8/8/8/R7/4K3 b - - 100 60").unwrap();
            let board_state = BoardState::new(board);

            assert!(!is_stockfish_to_move(&board_state, PieceColor::BLACK));
        }
    }
}
