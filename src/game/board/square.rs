use std::{fmt, hash::Hash, str::FromStr};

use bevy::prelude::*;
use shakmaty::{File, Rank};

use super::PieceColor;

#[derive(Component, Clone, Copy, PartialEq, Eq, Hash)]
#[component(immutable)]
pub struct Square(pub shakmaty::Square);

impl Default for Square {
    fn default() -> Self {
        Self::DEFAULT
    }
}

macro_rules! define_square_consts {
    ($($labels:ident),+ $(,)?) => {
        $(pub const $labels: Self = Self(shakmaty::Square::$labels);)+
    }
}

impl Square {
    define_square_consts! {
        A1, B1, C1, D1, E1, F1, G1, H1,
        A2, B2, C2, D2, E2, F2, G2, H2,
        A3, B3, C3, D3, E3, F3, G3, H3,
        A4, B4, C4, D4, E4, F4, G4, H4,
        A5, B5, C5, D5, E5, F5, G5, H5,
        A6, B6, C6, D6, E6, F6, G6, H6,
        A7, B7, C7, D7, E7, F7, G7, H7,
        A8, B8, C8, D8, E8, F8, G8, H8,
    }
}

impl Square {
    pub const DEFAULT: Self = Self(shakmaty::Square::A1);

    pub fn file_to_char(file: File) -> char {
        file.char()
    }

    pub fn rank_to_char(rank: Rank) -> char {
        rank.char()
    }

    pub const fn new(square: shakmaty::Square) -> Self {
        Self(square)
    }

    pub fn from_coords(rank: Rank, file: File) -> Self {
        Self::new(shakmaty::Square::from_coords(file, rank))
    }

    pub fn get_file(self) -> File {
        self.0.file()
    }

    pub fn file_char(self) -> char {
        Self::file_to_char(self.get_file())
    }

    pub fn get_rank(self) -> Rank {
        self.0.rank()
    }

    pub fn rank_char(self) -> char {
        Self::rank_to_char(self.get_rank())
    }

    pub fn forward(self, color: PieceColor) -> Option<Self> {
        self.0.offset(color.0.fold_wb(8, -8)).map(Self)
    }

    pub fn backward(self, color: PieceColor) -> Option<Self> {
        self.0.offset(color.0.fold_wb(-8, 8)).map(Self)
    }
}

impl From<shakmaty::Square> for Square {
    fn from(square: shakmaty::Square) -> Self {
        Self(square)
    }
}

impl FromStr for Square {
    type Err = shakmaty::ParseSquareError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self(shakmaty::Square::from_str(s)?))
    }
}

impl PartialEq<shakmaty::Square> for Square {
    fn eq(&self, other: &shakmaty::Square) -> bool {
        self.0.eq(other)
    }
}

impl PartialEq<Square> for shakmaty::Square {
    fn eq(&self, other: &Square) -> bool {
        self.eq(&other.0)
    }
}

impl fmt::Debug for Square {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Square({})", self.0)
    }
}

impl fmt::Display for Square {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}
