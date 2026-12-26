//! Read models for the dashboard: the ticket queue and staff statistics.
use crate::{App, Result, tickets::Ticket};

#[derive(Default)]
pub struct QueueFilter<'a> {
    pub status: &'a str,
    pub type_id: Option<i64>,
    pub assignee: &'a str,
    /// Matches the ticket number, a tag, an intake answer, or the opener or closer id.
    pub search: &'a str,
    pub priority: Option<i32>,
    pub waiting: &'a str,
    /// Who is looking. Private claims of others are left out unless they manage the server.
    pub reader: &'a str,
    pub manages: bool,
}

/// One person's work in the period. Ratings count for whoever held the claim.
#[derive(sqlx::FromRow, Debug)]
pub struct StaffStats {
    pub user_id: String,
    pub claimed: i64,
    pub closed: i64,
    pub rating: Option<f64>,
    pub ratings: i64,
    pub first_response_secs: Option<f64>,
}

/// The whole team in the period. Waiting times are medians and 90th percentiles.
#[derive(sqlx::FromRow, Debug, serde::Serialize)]
pub struct TeamStats {
    pub opened: i64,
    pub closed: i64,
    pub reopened: i64,
    pub response: Option<f64>,
    pub response_slow: Option<f64>,
    pub resolution: Option<f64>,
    pub rating: Option<f64>,
    pub ratings: i64,
    /// Ratings of 4 or 5.
    pub satisfied: i64,
}

/// One row of the spreadsheet export. Answers and messages are left out on purpose.
#[derive(sqlx::FromRow, Debug)]
pub struct ExportRow {
    pub number: i64,
    pub kind: String,
    pub status: String,
    pub priority: i32,
    pub opener_id: String,
    pub claimed_by: Option<String>,
    pub closed_by: Option<String>,
    pub created_at: i64,
    pub first_response_at: Option<i64>,
    pub closed_at: Option<i64>,
    pub rating: Option<i32>,
    pub reopened: i32,
    pub tags: Vec<String>,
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
             AND ($6 = '' OR number::text = $6 OR opener_id = $6 OR closed_by = $6 OR lower($6) = ANY(tags) OR answers::text ILIKE '%' || $6 || '%')
             AND ($7::int IS NULL OR priority = $7)
             AND ($8 = '' OR (waiting = $8 AND status = 'open'))
             AND ($10 OR claimed_by IS NULL OR claimed_by = $9 OR type_id NOT IN (
               SELECT id FROM ticket_types WHERE guild_id=$1 AND options->>'claim_mode' = 'private'))
             ORDER BY (status = 'open') DESC, CASE WHEN status = 'open' THEN priority END DESC, id DESC LIMIT 100",
        )
        .bind(guild)
        .bind(types)
        .bind(filter.status)
        .bind(filter.type_id)
        .bind(filter.assignee)
        .bind(search)
        .bind(filter.priority)
        .bind(filter.waiting)
        .bind(filter.reader)
        .bind(filter.manages)
        .fetch_all(&self.db)
        .await?)
    }

    pub async fn staff_stats(
        &self,
        guild: &str,
        types: &[i64],
        days: i64,
    ) -> Result<Vec<StaffStats>> {
        Ok(sqlx::query_as(
            "WITH t AS (SELECT * FROM tickets WHERE guild_id=$1 AND type_id = ANY($2) AND created_at > $3),
             work AS (
               SELECT claimed_by AS user_id, 1 AS claimed, 0 AS closed, rating,
                 first_response_at - created_at AS response FROM t WHERE claimed_by IS NOT NULL
               UNION ALL SELECT closed_by, 0, 1, NULL, NULL FROM t
                 WHERE closed_by IS NOT NULL AND closed_by <> opener_id)
             SELECT user_id, sum(claimed)::bigint AS claimed, sum(closed)::bigint AS closed,
               avg(rating)::float8 AS rating, count(rating) AS ratings, avg(response)::float8 AS first_response_secs
             FROM work GROUP BY user_id ORDER BY closed DESC, claimed DESC LIMIT 25",
        )
        .bind(guild)
        .bind(types)
        .bind(crate::now() - days * 86_400)
        .fetch_all(&self.db)
        .await?)
    }

    pub async fn team_stats(&self, guild: &str, types: &[i64], days: i64) -> Result<TeamStats> {
        Ok(sqlx::query_as(
            "SELECT count(*) AS opened, count(*) FILTER (WHERE status IN ('closed','deleted')) AS closed,
               count(*) FILTER (WHERE reopened > 0) AS reopened,
               percentile_cont(0.5) WITHIN GROUP (ORDER BY first_response_at - created_at)::float8 AS response,
               percentile_cont(0.9) WITHIN GROUP (ORDER BY first_response_at - created_at)::float8 AS response_slow,
               percentile_cont(0.5) WITHIN GROUP (ORDER BY closed_at - created_at)::float8 AS resolution,
               avg(rating)::float8 AS rating, count(rating) AS ratings, count(*) FILTER (WHERE rating >= 4) AS satisfied
             FROM tickets WHERE guild_id=$1 AND type_id = ANY($2) AND created_at > $3 AND status <> 'failed'",
        )
        .bind(guild)
        .bind(types)
        .bind(crate::now() - days * 86_400)
        .fetch_one(&self.db)
        .await?)
    }

    pub async fn export_tickets(
        &self,
        guild: &str,
        types: &[i64],
        days: i64,
    ) -> Result<Vec<ExportRow>> {
        Ok(sqlx::query_as(
            "SELECT t.*, k.name AS kind FROM tickets t JOIN ticket_types k ON k.id=t.type_id
             WHERE t.guild_id=$1 AND t.type_id = ANY($2) AND t.created_at > $3 ORDER BY t.id DESC LIMIT 10000",
        )
        .bind(guild)
        .bind(types)
        .bind(crate::now() - days * 86_400)
        .fetch_all(&self.db)
        .await?)
    }
}
