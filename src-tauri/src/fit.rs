//! Does a model fit in this computer's memory? Only numbers here: nothing is asked or started.

use serde::Serialize;

use crate::machine::{Machine, MB};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Beside all that runs now.
    Fits,
    /// After other models of ours are unloaded.
    Swap,
    /// Part of it in the computer's memory.
    Slower,
    /// It would, if other programs did not hold the memory now.
    Busy,
    TooBig,
}

/// The working memory of the engine beside the weights and the context.
const WORK: u64 = 600 * MB;

/// What a model takes: its files, its context and room to work.
pub fn needs(files: u64, per_token: u64, fixed: u64, context: u64) -> u64 {
    files + per_token.saturating_mul(context) + fixed + WORK
}

/// The memory a model may use.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Room {
    pub card_total: u64,
    pub card_free: u64,
    /// Held by models of ours, that can be unloaded.
    pub card_ours: u64,
    pub ram_total: u64,
    pub ram_free: u64,
    pub ram_ours: u64,
}

impl Room {
    /// `keep_card` and `keep_ram` stay free for other programs.
    pub fn of(machine: &Machine, uses_card: bool, ours: (u64, u64), keep_card: u64, keep_ram: u64) -> Room {
        let mut room = Room {
            ram_total: machine.ram_total.saturating_sub(keep_ram),
            ram_free: machine.ram_free.saturating_sub(keep_ram),
            ram_ours: ours.1,
            ..Default::default()
        };
        // With shared memory the card's part is the computer's.
        if uses_card && !machine.shared {
            let cards = &machine.cards;
            room.card_total = cards.iter().map(|c| c.total.saturating_sub(keep_card)).sum();
            room.card_free = cards.iter().map(|c| c.free.unwrap_or(c.total.saturating_sub(ours.0)).saturating_sub(keep_card)).sum();
            room.card_ours = ours.0;
        } else {
            room.ram_ours += ours.0;
        }
        // Unloading cannot give back more than is taken.
        room.card_ours = room.card_ours.min(room.card_total.saturating_sub(room.card_free));
        room.ram_ours = room.ram_ours.min(room.ram_total.saturating_sub(room.ram_free));
        room
    }

    pub fn fit(&self, need: u64) -> Fit {
        let ram_after = self.ram_free + self.ram_ours;
        if self.card_total == 0 {
            return match need {
                n if n <= self.ram_free => Fit::Fits,
                n if n <= ram_after => Fit::Swap,
                n if n <= self.ram_total => Fit::Busy,
                _ => Fit::TooBig,
            };
        }
        let card_after = self.card_free + self.card_ours;
        match need {
            n if n <= self.card_free => Fit::Fits,
            n if n <= card_after => Fit::Swap,
            n if n <= card_after + ram_after => Fit::Slower,
            n if n <= self.card_total + self.ram_total => Fit::Busy,
            _ => Fit::TooBig,
        }
    }
}

/// "9.1 GB"
pub fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / (1024.0 * MB as f64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Card;

    const GB: u64 = 1024 * MB;

    fn computer(card: u64, card_free: u64, ram: u64, ram_free: u64) -> Machine {
        let cards = if card == 0 { vec![] } else { vec![Card { total: card * GB, free: Some(card_free * GB), ..Default::default() }] };
        Machine { ram_total: ram * GB, ram_free: ram_free * GB, cards, shared: false }
    }

    #[test]
    fn a_card_first_then_the_computers_memory() {
        let room = Room::of(&computer(16, 6, 32, 20), true, (4 * GB, 0), GB, 2 * GB);
        assert_eq!([5, 9, 27, 40, 60].map(|n| room.fit(n * GB)), [Fit::Fits, Fit::Swap, Fit::Slower, Fit::Busy, Fit::TooBig]);
    }

    #[test]
    fn without_a_card_everything_is_in_the_computers_memory() {
        for room in [Room::of(&computer(0, 0, 16, 8), true, (0, 2 * GB), GB, 2 * GB), Room::of(&computer(24, 24, 16, 8), false, (0, 2 * GB), GB, 2 * GB)] {
            assert_eq!([6, 8, 14, 15].map(|n| room.fit(n * GB)), [Fit::Fits, Fit::Swap, Fit::Busy, Fit::TooBig]);
        }
        let mac = Machine { shared: true, ..computer(0, 0, 16, 8) };
        assert_eq!(Room::of(&mac, true, (2 * GB, 0), GB, 2 * GB).fit(8 * GB), Fit::Swap);
    }

    #[test]
    fn a_card_that_does_not_tell_is_free_but_for_our_own_models() {
        let mut machine = computer(8, 8, 16, 8);
        machine.cards[0].free = None;
        let room = Room::of(&machine, true, (3 * GB, 0), GB, 0);
        assert_eq!((room.card_free, room.card_total), (4 * GB, 7 * GB));
        // More held back than there is: nothing fits, nothing breaks.
        assert_eq!(Room::of(&machine, true, (0, 0), 99 * GB, 99 * GB).fit(GB), Fit::TooBig);
    }

    #[test]
    fn a_longer_context_needs_more() {
        assert_eq!(needs(5 * GB, 32768, 0, 32768), 6 * GB + WORK);
        assert_eq!(gb(9 * GB + 100 * MB), "9.1 GB");
    }
}
