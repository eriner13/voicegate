//! Tenant management

use std::sync::Arc;

use crate::db::{Database, RateLimits, TenantRow};
use voicegate_common::{Account, AccountPlan, Tenant};

/// Tenant service
pub struct TenantService {
    db: Arc<Database>,
}

impl TenantService {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }

    /// Create a new tenant
    pub fn create_tenant(
        &self,
        email: &str,
        plan: AccountPlan,
    ) -> anyhow::Result<(Tenant, String)> {
        let (tenant_id, api_key) = self.db.create_tenant(email, plan)?;

        let tenant = Tenant {
            id: tenant_id,
            email: email.to_string(),
            api_key_hash: String::new(), // Don't expose hash
            plan,
            balance_seconds: 0,
            free_balance_seconds: if plan == AccountPlan::Free { 3600 } else { 0 },
            monthly_limit_minutes: None,
            is_active: true,
            created_at: chrono::Utc::now().timestamp(),
            updated_at: chrono::Utc::now().timestamp(),
        };

        Ok((tenant, api_key))
    }

    /// Authenticate by API key
    pub fn authenticate(&self, api_key: &str) -> anyhow::Result<Option<Tenant>> {
        let row = self.db.get_tenant_by_api_key(api_key)?;

        Ok(row.map(|r| self.row_to_tenant(r)))
    }

    /// Get account info for API response
    pub fn get_account(&self, _tenant_id: &str) -> anyhow::Result<Account> {
        // This would fetch from DB, simplified for now
        Ok(Account::new(
            "user@example.com".to_string(),
            3600,
            3600,
            AccountPlan::Free,
        ))
    }

    /// Check rate limits
    pub fn check_rate_limits(&self, tenant_id: &str) -> anyhow::Result<RateLimits> {
        let limits = self.db.get_rate_limits(tenant_id)?;
        Ok(limits.unwrap_or(RateLimits {
            requests_per_minute: 60,
            concurrent_streams: 10,
            max_audio_duration_seconds: 14400,
        }))
    }

    /// Check if tenant has sufficient balance
    pub fn check_balance(&self, _tenant_id: &str, _required_seconds: i64) -> anyhow::Result<bool> {
        // Would check actual balance in DB
        Ok(true)
    }

    /// Record usage time and deduct it from the tenant's balance
    pub fn record_usage(
        &self,
        tenant_id: &str,
        job_id: &str,
        duration_seconds: f64,
        model_tier: &str,
    ) -> anyhow::Result<()> {
        // Usage time is metered, not priced (see http::usage::calculate_cost).
        let cost = 0;

        self.db
            .record_usage(tenant_id, job_id, duration_seconds, model_tier, cost)?;

        Ok(())
    }

    fn row_to_tenant(&self, row: TenantRow) -> Tenant {
        let plan = match row.plan.as_str() {
            "free" => AccountPlan::Free,
            "standard" => AccountPlan::Standard,
            "turbo" => AccountPlan::Turbo,
            "enterprise" => AccountPlan::Enterprise,
            _ => AccountPlan::Free,
        };

        Tenant {
            id: row.id,
            email: row.email,
            api_key_hash: String::new(),
            plan,
            balance_seconds: row.balance_seconds,
            free_balance_seconds: row.free_balance_seconds,
            monthly_limit_minutes: row.monthly_limit_minutes,
            is_active: row.is_active == 1,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}
