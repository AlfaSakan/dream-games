use serde::{Serialize, Serializer};

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Suit {
    Clubs,
    Diamonds,
    Hearts,
    Spades,
}

/// rank: 1=Ace, 2–10, 11=Jack, 12=Queen, 13=King
/// Serializes as `{ "suit", "rank", "face_up": true }` when visible,
/// or `{ "face_up": false }` when hidden (dealer hole card).
#[derive(Debug, Clone)]
pub struct Card {
    pub suit: Suit,
    pub rank: u8,
    pub face_up: bool,
}

impl Serialize for Card {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        if self.face_up {
            let mut st = s.serialize_struct("Card", 3)?;
            st.serialize_field("suit", &self.suit)?;
            st.serialize_field("rank", &self.rank)?;
            st.serialize_field("face_up", &true)?;
            st.end()
        } else {
            let mut st = s.serialize_struct("Card", 1)?;
            st.serialize_field("face_up", &false)?;
            st.end()
        }
    }
}

impl Card {
    /// Blackjack point value: ace=11 (adjusted by `hand_value`), face cards=10.
    pub fn point_value(&self) -> u32 {
        match self.rank {
            1 => 11,
            2..=10 => u32::from(self.rank),
            _ => 10,
        }
    }
}

/// Compute hand total, counting only face-up cards.
/// Aces are counted as 11 then reduced to 1 to avoid busting.
pub fn hand_value(cards: &[Card]) -> u32 {
    let mut sum = 0u32;
    let mut aces = 0u32;
    for c in cards.iter().filter(|c| c.face_up) {
        if c.rank == 1 {
            aces += 1;
            sum += 11;
        } else {
            sum += c.point_value();
        }
    }
    while sum > 21 && aces > 0 {
        sum -= 10;
        aces -= 1;
    }
    sum
}

pub struct Deck {
    cards: Vec<Card>,
}

impl Deck {
    pub fn new() -> Self {
        let mut cards = Vec::with_capacity(52);
        for suit in [Suit::Clubs, Suit::Diamonds, Suit::Hearts, Suit::Spades] {
            for rank in 1u8..=13 {
                cards.push(Card { suit, rank, face_up: true });
            }
        }
        Self { cards }
    }

    /// Fisher-Yates shuffle using a seeded LCG (no external dependency).
    pub fn shuffle(&mut self) {
        use std::time::{SystemTime, UNIX_EPOCH};
        let seed = u64::from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_nanos(),
        );

        let n = self.cards.len();
        let mut rng = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);

        for i in (1..n).rev() {
            rng = rng
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            #[allow(clippy::cast_possible_truncation)]
            let j = ((rng >> 33) ^ (rng >> 17)) as usize % (i + 1);
            self.cards.swap(i, j);
        }
    }

    pub fn deal(&mut self) -> Option<Card> {
        self.cards.pop()
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }
}
