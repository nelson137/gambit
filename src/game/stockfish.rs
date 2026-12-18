use std::{
    borrow::Cow,
    collections::VecDeque,
    fs::{self, File},
    io::{BufRead, BufReader, Write},
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{self, ChildStdin, Stdio},
    str::FromStr,
};

use bevy::{prelude::*, tasks::IoTaskPool};
use crossbeam_channel::{Receiver, TryRecvError, unbounded};
use shakmaty::Position as _;

use super::{
    LoadGame,
    board::{BoardState, MovePiece, MovePieceCompleted, PieceColor, Square},
};

const STOCKFISH_EXECUTABLE: &[u8] =
    include_bytes!("../../target/stockfish/Stockfish-sf_15/src/stockfish");

/// The depth to which Stockfish searches a position.
const SEARCH_DEPTH: u32 = 15;

pub struct StockfishPlugin;

impl Plugin for StockfishPlugin {
    fn build(&self, app: &mut App) {
        // Resources
        #[cfg(feature = "debug-inspector")]
        app.init_resource::<SfCommunications>();
        app.init_resource::<SfProtocol>();
        app.init_resource::<StockfishPlayerColor>();
        // Messages
        app.add_message::<StockfishEvaluation>();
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
    /// Search the position that was sent last, to `SEARCH_DEPTH`.
    Go {
        depth: u32,
        /// The side that is to move in the position.
        side_to_move: PieceColor,
        /// Whether the game makes the best move of the search.
        play_best_move: bool,
    },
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
            Self::Go { .. } => Cow::Owned(format!("go depth {SEARCH_DEPTH}\n")),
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
/// the response before the next command is sent.
#[derive(Resource, Default)]
pub struct SfProtocol {
    state: SfState,
    command_queue: VecDeque<SfCommand>,
    /// The evaluation of the position by the search in progress, as of the last response with a
    /// score that was read. It is in pawns from the side of white, and infinite for a forced mate.
    search_evaluation: Option<f32>,
}

impl SfProtocol {
    #[cfg(any(test, feature = "debug-inspector"))]
    pub fn push_cmd(&mut self, command: SfCommand) {
        self.command_queue.push_back(command);
    }

    pub fn extend_cmds(&mut self, commands: impl IntoIterator<Item = SfCommand>) {
        self.command_queue.extend(commands);
    }

    /// Continue the conversation with the given responses of Stockfish, and return what the game
    /// does for it, in order. The responses are the ones that have arrived since the last call, in
    /// the order that they arrived.
    ///
    /// End the wait for a response once the response is among the given ones, and return what it
    /// holds. Then send the next commands, up to the first that Stockfish answers. Do nothing while
    /// the response has not arrived.
    ///
    /// The end of a search returns the evaluation of the position, and then the best move when the
    /// search was sent to make it.
    ///
    /// Only the wait that is in progress reads the given responses. A response that arrives while
    /// the conversation waits for none, or after the response that ends the wait, is dropped: it
    /// arrived before any later command was sent, so it answers none of them.
    fn advance(&mut self, responses: &[String]) -> Vec<SfOutput> {
        let mut outputs = Vec::new();

        if self.state != SfState::Idle {
            let Some(response) = self.read_responses(responses) else { return outputs };
            trace!(response, "Stockfish");

            if let SfState::WaitingFinishSearch { play_best_move, .. } = self.state {
                if let Some(evaluation) = self.search_evaluation.take() {
                    outputs.push(SfOutput::Evaluation(evaluation));
                }
                if play_best_move {
                    let (from_sq, to_sq) = parse_bestmove(response).unwrap_or_else(|| {
                        panic!("Invalid `bestmove` response from Stockfish: {response}")
                    });
                    outputs.push(SfOutput::BestMove { from_sq, to_sq });
                }
            }

            self.state = SfState::Idle;
        }

        while let Some(command) = self.command_queue.pop_front() {
            trace!(?command, "Stockfish");
            match command {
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
                SfCommand::Go { side_to_move, play_best_move, .. } => {
                    self.state = SfState::WaitingFinishSearch { side_to_move, play_best_move };
                    outputs.push(SfOutput::Send(command));
                    break;
                }
                _ => outputs.push(SfOutput::Send(command)),
            }
        }

        outputs
    }

    /// Read the given responses in order, up to the one that the state waits for, and return that
    /// response. Read all of them and return `None` when it is not among them.
    ///
    /// During a search, a response with a score sets the evaluation of the search.
    fn read_responses<'a>(&mut self, responses: &'a [String]) -> Option<&'a str> {
        for response in responses {
            if self.state.awaits(response) {
                return Some(response);
            }
            if let SfState::WaitingFinishSearch { side_to_move, .. } = self.state
                && let Some(score) = parse_info_score(response)
            {
                self.search_evaluation = Some(side_to_move.fold_wb(score, -score));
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
    WaitingFinishSearch {
        side_to_move: PieceColor,
        play_best_move: bool,
    },
}

impl SfState {
    /// Return whether the given response of Stockfish is the one that the state waits for.
    fn awaits(self, response: &str) -> bool {
        match self {
            Self::Idle => false,
            Self::WaitingUci => response == "uciok",
            Self::WaitingReady => response == "readyok",
            Self::WaitingFinishSearch { .. } => response.starts_with("bestmove"),
        }
    }
}

/// What the game does for the conversation with Stockfish.
#[derive(Debug, PartialEq)]
enum SfOutput {
    /// Send the command to Stockfish.
    Send(SfCommand),
    /// Make the best move of the search of Stockfish.
    BestMove { from_sq: Square, to_sq: Square },
    /// Show the evaluation of the position by Stockfish. It is in pawns from the side of white, and
    /// infinite for a forced mate.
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

/// Parse the score in the given `info` response of Stockfish to a search.
///
/// Return the score in pawns, from the side that is to move in the searched position. The score of
/// a forced mate is infinite: positive when the side to move mates, and negative when it is mated.
/// Return `None` when the response is not an `info` response with a score.
fn parse_info_score(response: &str) -> Option<f32> {
    let mut words = response.split_whitespace();
    if words.next()? != "info" {
        return None;
    }
    words.find(|word| *word == "score")?;
    let unit = words.next()?;
    let value: i32 = words.next()?.parse().ok()?;
    match unit {
        "cp" => Some(value as f32 / 100.0),
        "mate" if value > 0 => Some(f32::INFINITY),
        "mate" => Some(f32::NEG_INFINITY),
        _ => None,
    }
}

// ======================================================================
// Update

/// An evaluation by Stockfish of the position on the board, in pawns from the side of white. The
/// evaluation of a forced mate is infinite.
#[derive(Message)]
pub struct StockfishEvaluation(pub f32);

fn stockfish_update(
    mut commands: Commands,
    #[cfg(feature = "debug-inspector")] mut sf_comms: ResMut<SfCommunications>,
    mut stockfish: ResMut<Stockfish>,
    mut protocol: ResMut<SfProtocol>,
    mut evaluation_writer: MessageWriter<StockfishEvaluation>,
) {
    let responses: Vec<_> = stockfish.iter_responses().collect();

    let outputs = protocol.advance(&responses);

    #[cfg(feature = "debug-inspector")]
    sf_comms.extend(responses.into_iter().map(SfMessage::Response));

    for output in outputs {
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
                evaluation_writer.write(StockfishEvaluation(value));
            }
        }
    }
}

// ======================================================================
// Requests

/// Ask Stockfish to search the position on the board. Run when a move has been made.
///
/// The search produces the evaluation of the position, and the move of Stockfish when Stockfish is
/// to move. Without the `stockfish-player` feature Stockfish is never to move.
fn analyze_position_on_move_piece_completed(
    _move_piece_completed: On<MovePieceCompleted>,
    board_state: Res<BoardState>,
    #[cfg(feature = "stockfish-player")] sf_color: Res<StockfishPlayerColor>,
    mut protocol: ResMut<SfProtocol>,
) {
    #[cfg(feature = "stockfish-player")]
    let play_best_move = is_stockfish_to_move(&board_state, sf_color.0);
    #[cfg(not(feature = "stockfish-player"))]
    let play_best_move = false;

    protocol.extend_cmds([
        SfCommand::Position(board_state.fen()),
        SfCommand::Go {
            depth: SEARCH_DEPTH,
            side_to_move: board_state.side_to_move(),
            play_best_move,
        },
    ]);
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

    mod stockfish_plugin {
        use super::*;

        #[test]
        fn registers_evaluation_message() {
            let mut app = App::new();
            app.add_plugins(StockfishPlugin);

            assert!(app.world().contains_resource::<Messages<StockfishEvaluation>>());
        }
    }

    mod sf_protocol {
        use super::*;

        #[test]
        fn sends_nothing_without_commands() {
            let mut protocol = SfProtocol::default();

            assert_eq!(Vec::<SfOutput>::new(), protocol.advance(&[]));
        }

        #[test]
        fn sends_commands_in_order() {
            let mut protocol = SfProtocol::default();
            let go =
                SfCommand::Go { depth: 1, side_to_move: PieceColor::WHITE, play_best_move: false };
            protocol.push_cmd(SfCommand::UciNewGame);
            protocol
                .extend_cmds([SfCommand::Position("8/8/8/8/8/8/8/8 w - - 0 1".into()), go.clone()]);

            let expected = vec![
                SfOutput::Send(SfCommand::UciNewGame),
                SfOutput::Send(SfCommand::Position("8/8/8/8/8/8/8/8 w - - 0 1".into())),
                SfOutput::Send(go),
            ];
            assert_eq!(expected, protocol.advance(&[]));
        }

        #[test]
        fn stops_sending_at_command_that_stockfish_answers() {
            let mut protocol = SfProtocol::default();
            protocol.extend_cmds([SfCommand::Uci, SfCommand::UciNewGame]);

            assert_eq!(vec![SfOutput::Send(SfCommand::Uci)], protocol.advance(&[]));
            assert_eq!(Vec::<SfOutput>::new(), protocol.advance(&[]));
        }

        #[test]
        fn continues_sending_after_awaited_response() {
            let mut protocol = SfProtocol::default();
            protocol.extend_cmds([SfCommand::Uci, SfCommand::UciNewGame, SfCommand::IsReady]);
            protocol.advance(&[]);

            let responses = ["id name Stockfish 15".to_string(), "uciok".to_string()];

            let expected =
                vec![SfOutput::Send(SfCommand::UciNewGame), SfOutput::Send(SfCommand::IsReady)];
            assert_eq!(expected, protocol.advance(&responses));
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
                (
                    "go",
                    SfCommand::Go {
                        depth: 1,
                        side_to_move: PieceColor::WHITE,
                        play_best_move: false,
                    },
                    "info depth 15 score cp 43 pv e2e4 c7c5",
                    "bestmove e2e4 ponder c7c5",
                ),
            ];

            for (case, command, other_response, response) in cases {
                let mut protocol = SfProtocol::default();
                protocol.extend_cmds([command, SfCommand::UciNewGame]);
                protocol.advance(&[]);

                let outputs = protocol.advance(&[other_response.to_string()]);
                assert_eq!(Vec::<SfOutput>::new(), outputs, "case: {case}");

                let outputs = protocol.advance(&[response.to_string()]);
                let expected = SfOutput::Send(SfCommand::UciNewGame);
                assert_eq!(Some(&expected), outputs.last(), "case: {case}");
            }
        }

        #[test]
        fn finds_response_that_arrives_after_advance_that_found_none() {
            // Bug reproduction:
            // - Wait for a response of Stockfish before it has arrived
            // - The response arrives
            // - The response is skipped, so the wait for it never ends

            let mut protocol = SfProtocol::default();
            protocol.extend_cmds([SfCommand::IsReady, SfCommand::UciNewGame]);
            protocol.advance(&[]);
            assert_eq!(Vec::<SfOutput>::new(), protocol.advance(&[]));

            let outputs = protocol.advance(&["readyok".to_string()]);

            assert_eq!(vec![SfOutput::Send(SfCommand::UciNewGame)], outputs);
        }

        #[test]
        fn drops_response_that_arrives_while_idle() {
            // Bug reproduction:
            // - Send `go` through the debug inspector, which waits for no response
            // - The responses of that search arrive
            // - Make a move
            // - The search of the game ends at once, with the evaluation and the best move of the
            //   search of the debug inspector

            let mut protocol = SfProtocol::default();
            let responses = [
                "info depth 20 score cp 510 pv a2a4 a7a5".to_string(),
                "bestmove a2a4 ponder a7a5".to_string(),
            ];
            assert_eq!(Vec::<SfOutput>::new(), protocol.advance(&responses));

            let go =
                SfCommand::Go { depth: 1, side_to_move: PieceColor::WHITE, play_best_move: true };
            protocol.push_cmd(go.clone());
            assert_eq!(vec![SfOutput::Send(go)], protocol.advance(&[]));

            // The search of the game has no response yet.
            assert_eq!(Vec::<SfOutput>::new(), protocol.advance(&[]));
        }

        #[test]
        fn drops_response_that_arrives_after_awaited_response() {
            let mut protocol = SfProtocol::default();
            let go =
                SfCommand::Go { depth: 1, side_to_move: PieceColor::WHITE, play_best_move: true };
            protocol.extend_cmds([SfCommand::IsReady, go.clone()]);
            protocol.advance(&[]);

            // The best move arrived before the search was sent, so it does not answer the search.
            let responses = ["readyok".to_string(), "bestmove a2a4 ponder a7a5".to_string()];
            assert_eq!(vec![SfOutput::Send(go)], protocol.advance(&responses));

            assert_eq!(Vec::<SfOutput>::new(), protocol.advance(&[]));
        }

        #[test]
        fn returns_evaluation_of_search() {
            let mut protocol = SfProtocol::default();
            protocol.push_cmd(SfCommand::Go {
                depth: 1,
                side_to_move: PieceColor::WHITE,
                play_best_move: false,
            });
            protocol.advance(&[]);

            let responses = [
                "info depth 15 score cp 43 pv e2e4 c7c5".to_string(),
                "bestmove e2e4 ponder c7c5".to_string(),
            ];

            assert_eq!(vec![SfOutput::Evaluation(0.43)], protocol.advance(&responses));
        }

        #[test]
        fn returns_evaluation_of_last_score_of_search() {
            let mut protocol = SfProtocol::default();
            protocol.push_cmd(SfCommand::Go {
                depth: 1,
                side_to_move: PieceColor::WHITE,
                play_best_move: false,
            });
            protocol.advance(&[]);

            let responses = [
                "info depth 14 score cp 30 pv d2d4 d7d5".to_string(),
                "info depth 15 score cp 43 pv e2e4 c7c5".to_string(),
                "bestmove e2e4 ponder c7c5".to_string(),
            ];

            assert_eq!(vec![SfOutput::Evaluation(0.43)], protocol.advance(&responses));
        }

        #[test]
        fn returns_evaluation_from_side_of_white_on_turn_of_black() {
            // Bug reproduction:
            // - Load `r4bkr/ppp3pp/2n1b3/3Bp3/8/8/PPPP1PPP/RNB1K2R w KQ - 0 1` and play `a3`
            // - Black can win the bishop on `d5`
            // - The eval bar shows an advantage for white

            let mut protocol = SfProtocol::default();
            protocol.push_cmd(SfCommand::Go {
                depth: 1,
                side_to_move: PieceColor::BLACK,
                play_best_move: false,
            });
            protocol.advance(&[]);

            // Stockfish scores a position from the side that is to move.
            let responses = [
                "info depth 15 score cp 768 pv e6d5 f2f3".to_string(),
                "bestmove e6d5 ponder f2f3".to_string(),
            ];

            assert_eq!(vec![SfOutput::Evaluation(-7.68)], protocol.advance(&responses));
        }

        #[test]
        fn returns_infinite_evaluation_for_forced_mate() {
            // Bug reproduction:
            // - Load `r4bkr/ppp3pp/2n1b3/3Bp3/8/8/PPPP1PPP/RNB1K2R w KQ - 0 1`, where white mates
            //   in one, and play `a3` and `a6`
            // - White still mates in one
            // - The eval bar shows an advantage of two pawns for white

            let mut protocol = SfProtocol::default();
            protocol.push_cmd(SfCommand::Go {
                depth: 1,
                side_to_move: PieceColor::WHITE,
                play_best_move: false,
            });
            protocol.advance(&[]);

            let responses =
                ["info depth 15 score mate 1 pv d5e6".to_string(), "bestmove d5e6".to_string()];

            assert_eq!(vec![SfOutput::Evaluation(f32::INFINITY)], protocol.advance(&responses));
        }

        #[test]
        fn keeps_evaluation_of_search_until_best_move_arrives() {
            let mut protocol = SfProtocol::default();
            protocol.push_cmd(SfCommand::Go {
                depth: 1,
                side_to_move: PieceColor::WHITE,
                play_best_move: false,
            });
            protocol.advance(&[]);

            let outputs = protocol.advance(&["info depth 15 score cp 43 pv e2e4 c7c5".to_string()]);
            assert_eq!(Vec::<SfOutput>::new(), outputs);
            let outputs = protocol.advance(&["bestmove e2e4 ponder c7c5".to_string()]);

            assert_eq!(vec![SfOutput::Evaluation(0.43)], outputs);
        }

        #[test]
        fn returns_evaluation_of_position_without_legal_move() {
            let mut protocol = SfProtocol::default();
            protocol.push_cmd(SfCommand::Go {
                depth: 1,
                side_to_move: PieceColor::BLACK,
                play_best_move: false,
            });
            protocol.advance(&[]);

            // Black is checkmated.
            let responses =
                ["info depth 0 score mate 0".to_string(), "bestmove (none)".to_string()];

            assert_eq!(vec![SfOutput::Evaluation(f32::INFINITY)], protocol.advance(&responses));
        }

        #[test]
        fn returns_best_move_of_search_after_evaluation() {
            let mut protocol = SfProtocol::default();
            protocol.push_cmd(SfCommand::Go {
                depth: 1,
                side_to_move: PieceColor::BLACK,
                play_best_move: true,
            });
            protocol.advance(&[]);

            let responses = [
                "info depth 15 score cp -31 pv e7e5 g1f3".to_string(),
                "bestmove e7e5 ponder g1f3".to_string(),
            ];

            let expected = vec![
                SfOutput::Evaluation(0.31),
                SfOutput::BestMove { from_sq: Square::E7, to_sq: Square::E5 },
            ];
            assert_eq!(expected, protocol.advance(&responses));
        }

        #[test]
        #[should_panic(expected = "Invalid `bestmove` response from Stockfish: bestmove (none)")]
        fn panics_on_best_move_without_move() {
            let mut protocol = SfProtocol::default();
            protocol.push_cmd(SfCommand::Go {
                depth: 1,
                side_to_move: PieceColor::BLACK,
                play_best_move: true,
            });
            protocol.advance(&[]);

            protocol.advance(&["bestmove (none)".to_string()]);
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

    mod parse_info_score {
        use super::*;

        #[test]
        fn parses_score_in_pawns() {
            let response = "info depth 15 seldepth 17 multipv 1 score cp 43 nodes 150042 nps \
                            714485 hashfull 55 tbhits 0 time 210 pv e2e4 c7c5";
            let actual = parse_info_score(response);
            assert_eq!(Some(0.43), actual);
        }

        #[test]
        fn parses_score_against_side_to_move() {
            let actual = parse_info_score("info depth 15 seldepth 19 score cp -148 pv e2a6 h3g2");
            assert_eq!(Some(-1.48), actual);
        }

        #[test]
        fn parses_mate_by_side_to_move_as_infinite() {
            let actual = parse_info_score("info depth 12 seldepth 2 score mate 1 pv d5e6");
            assert_eq!(Some(f32::INFINITY), actual);
        }

        #[test]
        fn parses_mate_of_side_to_move_as_negative_infinite() {
            let actual = parse_info_score("info depth 12 seldepth 6 score mate -3 pv g8h8 d5e6");
            assert_eq!(Some(f32::NEG_INFINITY), actual);
        }

        #[test]
        fn parses_score_of_checkmated_side_to_move_as_negative_infinite() {
            let actual = parse_info_score("info depth 0 score mate 0");
            assert_eq!(Some(f32::NEG_INFINITY), actual);
        }

        #[test]
        fn rejects_info_response_without_score() {
            let actual = parse_info_score("info depth 15 currmove e2e4 currmovenumber 1");
            assert_eq!(None, actual);
        }

        #[test]
        fn rejects_score_without_value() {
            let actual = parse_info_score("info depth 15 score cp");
            assert_eq!(None, actual);
        }

        #[test]
        fn rejects_response_that_is_not_info() {
            let actual = parse_info_score("bestmove e2e4 ponder c7c5");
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
        fn sends_position_of_board_before_search() {
            // Bug reproduction:
            // - Make a move
            // - Stockfish is asked for the evaluation without the position of the board
            // - The eval bar shows the evaluation of the position that Stockfish was sent last, or
            //   of the start position when it was sent none

            let mut app = build_app("4k3/8/8/8/8/8/8/3QK3 w - - 0 1", PieceColor::WHITE);

            app.world_mut().trigger(MovePiece::new(Square::D1, Square::D4, None, false));
            app.update();

            let mut protocol = app.world_mut().resource_mut::<SfProtocol>();
            let expected = vec![
                SfOutput::Send(SfCommand::Position("4k3/8/8/8/3Q4/8/8/4K3 b - - 1 1".to_string())),
                SfOutput::Send(SfCommand::Go {
                    depth: SEARCH_DEPTH,
                    side_to_move: PieceColor::BLACK,
                    play_best_move: false,
                }),
            ];
            assert_eq!(expected, protocol.advance(&[]));
        }

        #[cfg(feature = "stockfish-player")]
        #[test]
        fn plays_best_move_of_search_on_turn_of_stockfish() {
            let mut app = build_app("4k3/8/8/8/8/8/8/3QK3 w - - 0 1", PieceColor::BLACK);

            app.world_mut().trigger(MovePiece::new(Square::D1, Square::D4, None, false));
            app.update();

            let protocol = app.world().resource::<SfProtocol>();
            let expected = VecDeque::from([
                SfCommand::Position("4k3/8/8/8/3Q4/8/8/4K3 b - - 1 1".to_string()),
                SfCommand::Go {
                    depth: SEARCH_DEPTH,
                    side_to_move: PieceColor::BLACK,
                    play_best_move: true,
                },
            ]);
            assert_eq!(expected, protocol.command_queue);
        }

        #[cfg(feature = "stockfish-player")]
        #[test]
        fn plays_no_best_move_on_turn_of_other_player() {
            let mut app = build_app("4k3/8/8/8/8/8/8/3QK3 w - - 0 1", PieceColor::WHITE);

            app.world_mut().trigger(MovePiece::new(Square::D1, Square::D4, None, false));
            app.update();

            let protocol = app.world().resource::<SfProtocol>();
            let expected = VecDeque::from([
                SfCommand::Position("4k3/8/8/8/3Q4/8/8/4K3 b - - 1 1".to_string()),
                SfCommand::Go {
                    depth: SEARCH_DEPTH,
                    side_to_move: PieceColor::BLACK,
                    play_best_move: false,
                },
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
