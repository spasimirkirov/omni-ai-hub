//! One request on its way: what the statistics will say about it. Written when it ends, however
//! it ends. Never holds a word of what was asked or answered.

use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::catalog;
use crate::config::Price;
use crate::doings::{Here, Step};
use crate::info;
use crate::routing::Target;
use crate::server::{AppState, Caller};
use crate::upstream::{Failover, UpstreamError};
use crate::usage::{Row, Tokens};

pub struct Call {
    state: Arc<AppState>,
    started: Instant,
    pub row: Row,
    pub tokens: Tokens,
    /// Not a request to a model: leave no line.
    pub silent: bool,
    price: Option<(Price, &'static str)>,
    /// It never reached a provider that could have run it.
    refused: bool,
    /// What the window shows of it.
    step: Option<Step>,
}

impl Call {
    pub fn new(state: &Arc<AppState>, caller: &Caller, kind: &str, alias: Option<String>) -> Call {
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        // Until an answer is there, a program that hangs up is what ended it.
        let row = Row { at, app: caller.id.clone(), kind: kind.into(), alias, status: 200, error: "stopped".into(), ..Default::default() };
        Call { state: state.clone(), started: Instant::now(), row, tokens: Tokens::default(), silent: false, price: None, refused: false, step: None }
    }

    /// Where its task is seen and stopped.
    pub fn here(&self) -> Option<Here> {
        self.step.as_ref().map(Step::here)
    }

    /// Its work goes on after the answer, and says itself how it ends.
    pub fn goes_on(&mut self) {
        if let Some(step) = self.step.take() {
            step.leave();
        }
    }

    /// The request goes to this model now.
    pub fn asks(&mut self, target: &Target) {
        self.row.attempts += 1;
        self.row.provider = target.provider.id.clone();
        self.row.model = target.model.clone();
        if !self.silent {
            if let Some(before) = self.step.take() {
                before.end(false);
            }
            self.step = Some(self.state.doings.task(&self.row.app, &self.row.kind, &target.id(), format!("Calling {} with {}", target.provider.name, target.model)));
        }
        let own = target.provider.models.iter().find(|m| m.id == target.model).and_then(|m| m.price);
        let nothing = Price::default();
        self.price = match own {
            Some(price) => Some((price, "yours")),
            None if target.model.ends_with(":free") => Some((nothing, "free")),
            // Local models run on the user's own computers; the unofficial services have no accounts.
            None if target.provider.preset().is_some_and(|p| matches!(p.category, "own" | "local" | "legacy" | "unofficial")) => Some((nothing, "free")),
            None => catalog::price(&target.provider, &target.model).map(|p| (p, "catalog")),
        };
    }

    pub fn first_token(&mut self) {
        if self.row.first_ms.is_none() {
            self.row.first_ms = Some(self.started.elapsed().as_millis() as u64);
        }
    }

    pub fn failed(&mut self, error: &UpstreamError) {
        self.row.status = error.status;
        self.row.error = error.code.into();
        // Stopped halfway, it may have cost something.
        self.refused = error.code != crate::upstream::STOPPED && (error.failover == Failover::Safe || (400..500).contains(&error.status));
    }

    pub fn units(&mut self, count: u64, unit: &str) {
        self.row.units = Some(count);
        self.row.unit = Some(unit.into());
    }

    /// (billionths of a dollar, who says so)
    fn cost(&self) -> (Option<i64>, &'static str) {
        let t = &self.tokens;
        // Only OpenRouter's own number is a price in dollars.
        let is_openrouter = self.state.store.provider(&self.row.provider).is_some_and(|p| p.preset == "openrouter");
        if let Some(cost) = t.cost.filter(|c| is_openrouter && c.is_finite() && *c >= 0.0) {
            return (Some((cost * 1e9).round() as i64), "provider");
        }
        match self.price {
            Some((_, "free")) => (Some(0), "free"),
            Some((price, from)) if t.input.is_some() || t.output.is_some() => (Some(cost_nano(price, t)), from),
            // Refused before any work: nothing to pay.
            _ if self.refused => (Some(0), ""),
            _ => (None, ""),
        }
    }
}

/// Micro-dollars per million tokens times tokens, in billionths of a dollar.
fn cost_nano(price: Price, tokens: &Tokens) -> i64 {
    let input = tokens.input.unwrap_or(0) as u128;
    let cached = (tokens.cached.unwrap_or(0) as u128).min(input);
    let sum = (input - cached) * price.input as u128
        + cached * price.cached.unwrap_or(price.input) as u128
        + tokens.output.unwrap_or(0) as u128 * price.output as u128;
    ((sum + 500) / 1000) as i64
}

impl Drop for Call {
    fn drop(&mut self) {
        if self.silent {
            return;
        }
        if let Some(step) = self.step.take() {
            match self.row.error.as_str() {
                "stopped" => step.stopped(),
                error => step.end(error.is_empty()),
            }
        }
        let (cost, from) = self.cost();
        self.row.cost_nano = cost;
        self.row.cost_from = from.into();
        self.row.total_ms = self.started.elapsed().as_millis() as u64;
        self.row.input = self.tokens.input;
        self.row.output = self.tokens.output;
        self.row.cached = self.tokens.cached;
        self.row.reasoning = self.tokens.reasoning;
        info!("{} via {} done in {:.1} s", self.row.kind, self.row.provider, self.started.elapsed().as_secs_f64());
        if let Some(usage) = &self.state.usage {
            usage.add(std::mem::take(&mut self.row));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn costs_are_whole_numbers_and_cached_tokens_are_cheaper() {
        let price = Price { input: 2_500_000, output: 10_000_000, cached: Some(1_250_000) };
        let tokens = Tokens { input: Some(1000), output: Some(100), cached: Some(400), ..Default::default() };
        // 600 x $2.5 + 400 x $1.25 + 100 x $10 per million = $0.003
        assert_eq!(cost_nano(price, &tokens), 3_000_000);
        assert_eq!(cost_nano(Price { cached: None, ..price }, &tokens), 3_500_000);
    }
}
