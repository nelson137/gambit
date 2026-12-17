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

use crate::game::eval_bar::EvaluationUpdate;

use super::{
    LoadGame,
    board::{MovePiece, MovePieceCompleted, PieceColor, Square},
};

const STOCKFISH_EXECUTABLE: &[u8] =
    include_bytes!("../../target/stockfish/Stockfish-sf_15/src/stockfish");

pub struct StockfishPlugin;

impl Plugin for StockfishPlugin {
    fn build(&self, app: &mut App) {
        // Resources
        app.init_resource::<SfCommunications>();
        app.init_resource::<StockfishPlayerColor>();
        // Observers
        app.add_observer(update_eval_bar);
        app.add_observer(set_stockfish_player_color_on_load_game);
        app.add_observer(stockfish_move);
        // Systems
        app.add_systems(PostStartup, initialize_stockfish);
        app.add_systems(PostUpdate, stockfish_update);
    }
}

#[derive(Clone, Debug, Event)]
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

#[derive(Resource)]
pub struct Stockfish {
    stdin: ChildStdin,
    response: Receiver<String>,
    command_queue: VecDeque<SfCommand>,
}

impl Stockfish {
    fn new(stdin: ChildStdin, response: Receiver<String>) -> Self {
        Self { stdin, response, command_queue: VecDeque::new() }
    }

    // #[cfg(feature = "debug-inspector")]
    pub fn push_cmd(&mut self, command: SfCommand) {
        self.command_queue.push_back(command);
    }

    pub fn extend_cmds(&mut self, commands: impl IntoIterator<Item = SfCommand>) {
        self.command_queue.extend(commands);
    }

    fn pop_cmd(&mut self) -> Option<SfCommand> {
        self.command_queue.pop_front()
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

fn initialize_stockfish(mut commands: Commands) {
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

    let mut sf = Stockfish::new(stdin, response_rx);

    sf.extend_cmds([SfCommand::Uci, SfCommand::UciNewGame, SfCommand::IsReady]);

    commands.insert_resource(sf);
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

#[derive(Deref, DerefMut, Resource)]
pub struct SfCommunications(Vec<SfMessage>);

impl Default for SfCommunications {
    fn default() -> Self {
        Self(Vec::with_capacity(4000))
    }
}

impl SfCommunications {
    fn iter_responses_from<'a>(&'a self, cursor: &'a mut usize) -> impl Iterator<Item = &'a str> {
        let iter = self.0.iter().filter_map(SfMessage::as_response).skip(*cursor);
        CursorIterator::new(iter, cursor)
    }
}

pub enum SfMessage {
    #[cfg(feature = "debug-inspector")]
    Command(SfCommand),
    Response(String),
}

impl SfMessage {
    fn as_response(&self) -> Option<&str> {
        match self {
            Self::Response(response) => Some(response),
            #[cfg(feature = "debug-inspector")]
            Self::Command(_) => None,
        }
    }
}

struct CursorIterator<'a, I> {
    inner: I,
    cursor: &'a mut usize,
}

impl<'a, I> CursorIterator<'a, I> {
    fn new(inner: I, cursor: &'a mut usize) -> Self {
        Self { inner, cursor }
    }
}

impl<'a, I: Iterator> Iterator for CursorIterator<'a, I> {
    type Item = I::Item;

    fn next(&mut self) -> Option<Self::Item> {
        let item = self.inner.next()?;
        *self.cursor += 1;
        Some(item)
    }
}

#[derive(Clone, Copy, Debug, Default)]
enum SfState {
    #[default]
    Idle,
    WaitingUci,
    WaitingReady,
    WaitingFinishSearch,
    WaitingEval,
}

fn stockfish_update(
    mut commands: Commands,
    time: Res<Time>,
    mut sf_comms: ResMut<SfCommunications>,
    mut response_cursor: Local<usize>,
    mut sleep_timer: Local<Option<Timer>>,
    mut stockfish: ResMut<Stockfish>,
    mut sf_state: Local<SfState>,
    mut eval_bar_writer: MessageWriter<EvaluationUpdate>,
) {
    if let Some(st) = &mut *sleep_timer {
        st.tick(time.delta());
        if st.just_finished() {
            *sleep_timer = None;
        } else {
            return;
        }
    }

    sf_comms.extend(stockfish.iter_responses().map(SfMessage::Response));

    'is_waiting: {
        if let SfState::WaitingUci = *sf_state {
            for line in sf_comms.iter_responses_from(&mut response_cursor) {
                if line == "uciok" {
                    trace!(response = line, "Stockfish");
                    *sf_state = SfState::Idle;
                    break 'is_waiting;
                }
            }
            return;
        }
        if let SfState::WaitingReady = *sf_state {
            for line in sf_comms.iter_responses_from(&mut response_cursor) {
                if line == "readyok" {
                    trace!(response = line, "Stockfish");
                    *sf_state = SfState::Idle;
                    break 'is_waiting;
                }
            }
            return;
        }
        if let SfState::WaitingFinishSearch = *sf_state {
            for line in sf_comms.iter_responses_from(&mut response_cursor) {
                if line.starts_with("bestmove") {
                    trace!(response = line, "Stockfish");
                    *sf_state = SfState::Idle;

                    let (from_sq, to_sq) = parse_bestmove(line).unwrap_or_else(|| {
                        panic!("Invalid `bestmove` response from Stockfish: {line}")
                    });

                    commands.trigger(MovePiece::new(from_sq, to_sq, None, true));

                    break 'is_waiting;
                }
            }
            return;
        }
        if let SfState::WaitingEval = *sf_state {
            for line in sf_comms.iter_responses_from(&mut response_cursor) {
                if line.starts_with("Final evaluation") {
                    trace!(response = line, "Stockfish");
                    *sf_state = SfState::Idle;

                    match parse_final_evaluation(line) {
                        Some(value) => {
                            eval_bar_writer.write(EvaluationUpdate(value));
                        }
                        None => {
                            warn!(response = line, "Unexpected response from Stockfish to `eval`");
                        }
                    }

                    break 'is_waiting;
                }
            }
            return;
        }
    }

    // Stockfish state is `Idle`

    #[allow(unused_mut)]
    let mut write_cmd = |stockfish: &mut Stockfish, command: SfCommand| {
        #[cfg(feature = "debug-inspector")]
        sf_comms.push(SfMessage::Command(command.clone()));
        stockfish.write_cmd(command);
    };

    while let Some(command) = stockfish.pop_cmd() {
        trace!(?command, "Stockfish");
        match command {
            SfCommand::Sleep(ms) => {
                *sleep_timer = Some(Timer::from_seconds(ms as f32 / 1000.0, TimerMode::Once));
                return;
            }
            SfCommand::Uci => {
                *sf_state = SfState::WaitingUci;
                write_cmd(&mut stockfish, command);
                return;
            }
            SfCommand::IsReady => {
                *sf_state = SfState::WaitingReady;
                write_cmd(&mut stockfish, command);
                return;
            }
            SfCommand::Stop => {
                *sf_state = SfState::WaitingFinishSearch;
                write_cmd(&mut stockfish, command);
                return;
            }
            SfCommand::Eval => {
                *sf_state = SfState::WaitingEval;
                write_cmd(&mut stockfish, command);
                return;
            }
            _ => write_cmd(&mut stockfish, command),
        }
    }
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

fn update_eval_bar(
    _move_piece_completed: On<MovePieceCompleted>,
    mut stockfish: ResMut<Stockfish>,
) {
    stockfish.push_cmd(SfCommand::Eval);
}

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

#[cfg(feature = "stockfish-player")]
fn stockfish_move(
    _move_piece_completed: On<MovePieceCompleted>,
    board_state: Res<crate::game::board::BoardState>,
    sf_color: Res<StockfishPlayerColor>,
    mut stockfish: ResMut<Stockfish>,
) {
    if is_stockfish_to_move(&board_state, sf_color.0) {
        stockfish.extend_cmds([
            SfCommand::Position(board_state.fen()),
            SfCommand::Go,
            SfCommand::Sleep(2500),
            SfCommand::Stop,
        ]);
    }
}

#[cfg(not(feature = "stockfish-player"))]
fn stockfish_move(_load_game: On<LoadGame>) {}

/// Return whether Stockfish, which plays the given color, is to move in the given board state.
///
/// Nobody is to move once the game is over.
#[cfg(feature = "stockfish-player")]
fn is_stockfish_to_move(
    board_state: &crate::game::board::BoardState,
    sf_color: PieceColor,
) -> bool {
    board_state.side_to_move() == sf_color && board_state.game_over().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    mod iter_responses_from {
        use super::*;

        #[test]
        fn continues_after_last_response_of_previous_call() {
            let mut sf_comms = SfCommunications::default();
            let mut cursor = 0;
            sf_comms.push(SfMessage::Response("id name Stockfish 15".to_string()));
            sf_comms.push(SfMessage::Response("uciok".to_string()));
            sf_comms.push(SfMessage::Response("readyok".to_string()));
            // Stop at `uciok`, as a wait for it does
            sf_comms.iter_responses_from(&mut cursor).find(|&line| line == "uciok");

            let actual: Vec<_> = sf_comms.iter_responses_from(&mut cursor).collect();

            assert_eq!(vec!["readyok"], actual);
        }

        #[test]
        fn returns_response_that_arrives_after_call_that_found_none() {
            // Bug reproduction:
            // - Wait for a response of Stockfish before it has arrived
            // - The response arrives
            // - The response is skipped, so the wait for it never ends

            let mut sf_comms = SfCommunications::default();
            let mut cursor = 0;
            assert_eq!(None, sf_comms.iter_responses_from(&mut cursor).next());
            sf_comms.push(SfMessage::Response("readyok".to_string()));

            let actual: Vec<_> = sf_comms.iter_responses_from(&mut cursor).collect();

            assert_eq!(vec!["readyok"], actual);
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

    #[cfg(feature = "stockfish-player")]
    mod is_stockfish_to_move {
        use crate::game::board::{BoardState, parse_board};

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
