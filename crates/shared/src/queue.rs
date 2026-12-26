//! Read models for the dashboard: the ticket queue and staff statistics.
use crate::{App, Result, tickets::Ticket};

#[derive(Default)]
pub struct QueueFilter<'a> {
    pub status: &'a str,
    pub type_id: Option<i64>,
    pub assignee: &'a str,
    /// Matches the ticket number, opener id or an intake answer.
    pub search: &'a str,
    pub priority: Option<i32>,
}

#[derive(sqlx::FromRow, Debug)]
pub struct StaffStats {
    pub user_id: String,
    pub claimed: i64,
    pub closed: i64,
    pub rating: Option<f64>,
    pub ratings: i64,
    pub first_response_secs: Option<f64>,
}

impl App {
    /// Open tickets first by priority, then newest, limited to the ticket types the reader may see.
    pub async fn ticket_queue(
        &self,
        guild: &str,
        types: &[i64],
        filter: &QueueFilter<'_>,
    ) -> Result<Vec<Ticket>> {
        let search = filter
            .search
            .trim()
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        Ok(sqlx::query_as(
            "SELECT * FROM tickets WHERE guild_id=$1 AND type_id = ANY($2)
             AND ($3 = '' OR status = $3) AND ($4::bigint IS NULL OR type_id = $4)
             AND ($5 = '' OR claimed_by = $5)
             AND ($6 = '' OR number::text = $6 OR opener_id = $6 OR answers::text ILIKE '%' || $6 || '%')
             AND ($7::int IS NULL OR priority = $7)
             ORDER BY (status = 'open') DESC, CASE WHEN status = 'open' THEN priority END DESC, id DESC LIMIT 100",
        )
        .bind(guild)
        .bind(types)
        .bind(filter.status)
        .bind(filter.type_id)
        .bind(filter.assignee)
        .bind(search)
        .bind(filter.priority)
        .fetch_all(&self.db)
        .await?)
    }

    /// Work per claiming staff member over the last 30 days.
    pub async fn staff_stats(&self, guild: &str, types: &[i64]) -> Result<Vec<StaffStats>> {
        Ok(sqlx::query_as(
            "SELECT claimed_by AS user_id, count(*) AS claimed,
                count(*) FILTER (WHERE status IN ('closed','deleted')) AS closed,
                avg(rating)::float8 AS rating, count(rating) AS ratings,
                avg(first_response_at - created_at)::float8 AS first_response_secs
             FROM tickets WHERE guild_id=$1 AND type_id = ANY($2) AND claimed_by IS NOT NULL AND created_at > $3
             GROUP BY claimed_by ORDER BY closed DESC, claimed DESC LIMIT 25",
        )
        .bind(guild)
        .bind(types)
        .bind(crate::now() - 30 * 86_400)
        .fetch_all(&self.db)
        .await?)
    }
}
