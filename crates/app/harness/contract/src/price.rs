//! What a provider charges for one of its models, and what counted tokens come to by it: a price is
//! in millionths of a US dollar for a million tokens, a cost in millionths of one.
use ::program::Principal;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Usage;

const TOKENS_A_PRICE_IS_FOR: u128 = 1_000_000;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Price {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ModelPrice {
    pub provider: String,
    pub model: String,
    pub from: u64,
    pub price: Price,
    pub source: String,
    pub by: Principal,
    pub set_at: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

impl Price {
    pub fn of(&self, usage: &Usage) -> Cost {
        let of = |price: u64, tokens: u64| {
            let cost = u128::from(price) * u128::from(tokens) / TOKENS_A_PRICE_IS_FOR;
            u64::try_from(cost).unwrap_or(u64::MAX)
        };
        Cost {
            input: of(self.input, usage.input),
            output: of(self.output, usage.output),
            cache_read: of(self.cache_read, usage.cache_read),
            cache_write: of(self.cache_write, usage.cache_write),
        }
    }
}

impl ModelPrice {
    pub fn at<'a>(
        prices: &'a [ModelPrice],
        provider: &str,
        model: &str,
        time: u64,
    ) -> Option<&'a ModelPrice> {
        prices
            .iter()
            .filter(|row| row.provider == provider && row.model == model && row.from <= time)
            .max_by_key(|row| row.from)
    }
}

impl Cost {
    pub fn all(&self) -> u64 {
        [self.output, self.cache_read, self.cache_write]
            .into_iter()
            .fold(self.input, u64::saturating_add)
    }

    pub fn add(&mut self, other: &Cost) {
        self.input = self.input.saturating_add(other.input);
        self.output = self.output.saturating_add(other.output);
        self.cache_read = self.cache_read.saturating_add(other.cache_read);
        self.cache_write = self.cache_write.saturating_add(other.cache_write);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPUS: Price = Price {
        input: 4_000_000,
        output: 20_000_000,
        cache_read: 200_000,
        cache_write: 8_000_000,
    };

    fn row(model: &str, from: u64) -> ModelPrice {
        ModelPrice {
            provider: "anthropic".into(),
            model: model.into(),
            from,
            price: OPUS,
            source: "https://example.com/pricing".into(),
            by: Principal::Account(1),
            set_at: from,
        }
    }

    #[test]
    fn each_kind_of_token_costs_its_own_price() {
        let cost = OPUS.of(&Usage {
            input: 1_000_000,
            output: 500_000,
            cache_read: 10_000_000,
            cache_write: 250_000,
        });
        let dollars = |cost: u64| cost as f64 / 1e6;
        assert_eq!(dollars(cost.input), 4.);
        assert_eq!(dollars(cost.output), 10.);
        assert_eq!(dollars(cost.cache_read), 2.);
        assert_eq!(dollars(cost.cache_write), 2.);
        assert_eq!(dollars(cost.all()), 18.);
    }

    #[test]
    fn a_week_of_a_busy_network_is_counted_whole() {
        let week = Usage {
            cache_write: 1_000_000_000_000,
            ..Usage::default()
        };
        assert_eq!(OPUS.of(&week).cache_write, 8_000_000_000_000);
    }

    #[test]
    fn an_hour_costs_what_was_charged_then_and_nothing_before_the_first_price() {
        let prices = [row("a", 10), row("a", 30), row("b", 0)];
        let from = |model: &str, time| {
            ModelPrice::at(&prices, "anthropic", model, time).map(|row| row.from)
        };
        assert_eq!(from("a", 9), None);
        assert_eq!(from("a", 10), Some(10));
        assert_eq!(from("a", 29), Some(10));
        assert_eq!(from("a", 30), Some(30));
        assert_eq!(from("b", 30), Some(0));
        assert_eq!(from("c", 30), None);
        assert_eq!(ModelPrice::at(&prices, "openai", "a", 30), None);
    }
}
