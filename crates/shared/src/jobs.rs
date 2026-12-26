//! Durable scheduled work with leases and bounded retries.
use crate::{App, Result, now};

impl App {
    pub async fn schedule(
        &self,
        kind: &str,
        guild: &str,
        dedupe: &str,
        target: i64,
        run_at: i64,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO jobs (kind, guild_id, dedupe, target, run_at) VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (dedupe) DO NOTHING",
        )
        .bind(kind)
        .bind(guild)
        .bind(dedupe)
        .bind(target)
        .bind(run_at)
        .execute(&self.db)
        .await?;
        Ok(())
    }

    /// Lease and run due jobs. Safe to call from several processes.
    pub async fn run_due_jobs(&self) -> Result<usize> {
        let jobs: Vec<(i64, String, String, i64, i32)> = sqlx::query_as(
            "UPDATE jobs SET leased_until=$1+60, attempts=attempts+1 WHERE id IN (
               SELECT id FROM jobs WHERE NOT done AND run_at <= $1 AND leased_until <= $1
               ORDER BY run_at LIMIT 20 FOR UPDATE SKIP LOCKED)
             RETURNING id, kind, guild_id, target, attempts",
        )
        .bind(now())
        .fetch_all(&self.db)
        .await?;
        let count = jobs.len();
        for (id, kind, guild, target, attempts) in jobs {
            match self.run_job(&kind, &guild, target).await {
                Ok(()) => {
                    sqlx::query("UPDATE jobs SET done=true WHERE id=$1")
                        .bind(id)
                        .execute(&self.db)
                        .await?;
                }
                Err(error) => {
                    tracing::warn!(%kind, %guild, attempts, %error, "job failed");
                    sqlx::query("UPDATE jobs SET last_error=$2, run_at=$3, leased_until=0, done=$4 WHERE id=$1")
                        .bind(id)
                        .bind(error.to_string())
                        .bind(now() + (30i64 << attempts.min(8)))
                        .bind(attempts >= 8)
                        .execute(&self.db)
                        .await?;
                }
            }
        }
        Ok(count)
    }

    async fn run_job(&self, kind: &str, guild: &str, target: i64) -> Result<()> {
        match kind {
            "giveaway_draw" => {
                self.draw_giveaway(guild, target).await?;
            }
            "ticket_reconcile" => {
                let ticket = self.ticket(guild, target).await?;
                if matches!(ticket.status.as_str(), "pending" | "uncertain")
                    && self.reconcile_ticket(&ticket).await?.is_none()
                {
                    sqlx::query("UPDATE tickets SET status='failed' WHERE id=$1")
                        .bind(target)
                        .execute(&self.db)
                        .await?;
                }
            }
            other => return Err(crate::Error::Internal(format!("unknown job {other}"))),
        }
        Ok(())
    }

    /// Periodic maintenance: stale reservations, inactivity and retention.
    pub async fn sweep(&self) -> Result<()> {
        let stale: Vec<(i64, String)> = sqlx::query_as(
            "SELECT id, guild_id FROM tickets WHERE status='pending' AND created_at < $1 LIMIT 100",
        )
        .bind(now() - 120)
        .fetch_all(&self.db)
        .await?;
        for (id, guild) in stale {
            self.schedule(
                "ticket_reconcile",
                &guild,
                &format!("reconcile:{id}"),
                id,
                now(),
            )
            .await?;
        }
        self.sweep_inactive_tickets().await?;
        for sql in [
            "DELETE FROM transcripts WHERE expires_at < $1",
            "DELETE FROM transcript_links WHERE expires_at < $1",
            "DELETE FROM sessions WHERE expires_at < $1",
            "DELETE FROM confirmations WHERE expires_at < $1",
            "DELETE FROM processed WHERE at < $1 - 7 * 86400",
            "DELETE FROM xp_weekly WHERE week < ($1 / 86400 + 3) / 7 - 8",
            "DELETE FROM protection_log p WHERE at < $1 - 86400 * coalesce(
               (SELECT (data->>'retention_days')::int FROM settings s WHERE s.guild_id=p.guild_id AND module='logging'), 90)",
        ] {
            sqlx::query(sql).bind(now()).execute(&self.db).await?;
        }
        Ok(())
    }
}
