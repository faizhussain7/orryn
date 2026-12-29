use chrono::Local;
use serde::{Deserialize, Serialize};

use super::Model;
use crate::state::OrrynState;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Spent {
    pub account: String,
    pub month: String,
    pub asked: u32,
    pub read: u64,
    pub wrote: u64,
    pub dollars: f64,
    #[serde(default)]
    pub unpriced: bool,
}

fn month() -> String {
    Local::now().format("%Y-%m").to_string()
}

pub fn dollars(amount: f64) -> String {
    match amount {
        some if some <= 0.0 => "$0".into(),
        some if some < 0.01 => "under $0.01".into(),
        some => format!("${some:.2}"),
    }
}

impl OrrynState {
    pub fn spend(&mut self, account: &str, model: &Model, read: u64, wrote: u64) {
        let now = month();
        self.spent.retain(|one| one.month == now);
        let at = self.spent.iter().position(|one| one.account == account).unwrap_or_else(|| {
            self.spent.push(Spent { account: account.to_string(), month: now, ..Spent::default() });
            self.spent.len() - 1
        });
        let one = &mut self.spent[at];
        one.asked = one.asked.saturating_add(1);
        one.read += read;
        one.wrote += wrote;
        match model.cost {
            Some(cost) => one.dollars += (read as f64 * cost.read + wrote as f64 * cost.write) / 1e6,
            None => one.unpriced |= !model.free,
        }
        self.write_spent();
    }

    pub fn spent_by(&self, account: &str) -> Option<&Spent> {
        let now = month();
        self.spent.iter().find(|one| one.account == account && one.month == now)
    }
}
