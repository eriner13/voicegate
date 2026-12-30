//! Account models

use rkyv::{Archive, Deserialize, Serialize};
use serde::{Deserialize as SerdeDeserialize, Serialize as SerdeSerialize};

/// Account plan type
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
    Archive,
    Serialize,
    Deserialize,
    Default,
)]
#[serde(rename_all = "snake_case")]
pub enum AccountPlan {
    #[default]
    Free,
    Standard,
    Turbo,
    Enterprise,
}

/// Account information response (follows the Rev.ai job API shape)
#[derive(Debug, Clone, SerdeSerialize, SerdeDeserialize, Archive, Serialize, Deserialize)]
pub struct Account {
    /// Account email
    pub email: String,

    /// Available balance in seconds
    pub balance_seconds: i64,

    /// Available balance in minutes
    pub balance_minutes: f64,

    /// Free tier balance remaining (seconds)
    pub free_balance_seconds: i64,

    /// Account plan
    pub plan: AccountPlan,
}

impl Account {
    /// Calculate balance_minutes from balance_seconds
    pub fn new(
        email: String,
        balance_seconds: i64,
        free_balance_seconds: i64,
        plan: AccountPlan,
    ) -> Self {
        Self {
            email,
            balance_seconds,
            balance_minutes: balance_seconds as f64 / 60.0,
            free_balance_seconds,
            plan,
        }
    }
}

/// Internal tenant data stored in SQLite
#[derive(Debug, Clone, SerdeSerialize, SerdeDeserialize)]
pub struct Tenant {
    /// Tenant ID
    pub id: String,

    /// Account email
    pub email: String,

    /// Hashed API key
    pub api_key_hash: String,

    /// Account plan
    pub plan: AccountPlan,

    /// Total balance in seconds (paid)
    pub balance_seconds: i64,

    /// Free tier balance remaining
    pub free_balance_seconds: i64,

    /// Monthly rate limit (minutes)
    pub monthly_limit_minutes: Option<i64>,

    /// Is account active
    pub is_active: bool,

    /// Creation timestamp (Unix epoch seconds)
    pub created_at: i64,

    /// Last updated timestamp
    pub updated_at: i64,
}

impl Tenant {
    /// Convert to Account response
    pub fn to_account(&self) -> Account {
        Account::new(
            self.email.clone(),
            self.balance_seconds,
            self.free_balance_seconds,
            self.plan,
        )
    }
}

/// Usage record for billing
#[derive(Debug, Clone, SerdeSerialize, SerdeDeserialize)]
pub struct UsageRecord {
    /// Tenant ID
    pub tenant_id: String,

    /// Job ID
    pub job_id: String,

    /// Duration in seconds
    pub duration_seconds: f64,

    /// Model tier used
    pub model_tier: String,

    /// Cost in microdollars (1/1,000,000 of a dollar)
    pub cost_microdollars: i64,

    /// Timestamp (Unix epoch seconds)
    pub timestamp: i64,
}
