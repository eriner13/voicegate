//! Output formatting for CLI

use colored::Colorize;
use voicegate_common::{Account, Job, JobStatus, Transcript};

/// Output format enum for clap
#[derive(Debug, Clone, Copy, Default, clap::ValueEnum)]
pub enum OutputFormat {
    #[default]
    Json,
    Text,
    Srt,
    Vtt,
}

impl OutputFormat {
    /// Format a transcript according to the output format
    pub fn format_transcript(&self, transcript: &Transcript) -> String {
        match self {
            OutputFormat::Json => serde_json::to_string_pretty(transcript).unwrap_or_default(),
            OutputFormat::Text => transcript.to_plain_text(),
            OutputFormat::Srt => transcript.to_srt(),
            OutputFormat::Vtt => transcript.to_vtt(),
        }
    }
}

/// Format a job for terminal output
pub fn format_job(job: &Job, format: OutputFormat) -> String {
    match format {
        OutputFormat::Json => serde_json::to_string_pretty(job).unwrap_or_default(),
        _ => format_job_text(job),
    }
}

/// Format a job as human-readable text
fn format_job_text(job: &Job) -> String {
    let status = match job.status {
        JobStatus::InProgress => "in_progress".yellow(),
        JobStatus::Transcribed => "transcribed".green(),
        JobStatus::Failed => "failed".red(),
    };

    let mut output = format!(
        "Job ID:    {}\n\
         Status:    {}\n\
         Type:      {:?}\n\
         Created:   {}",
        job.id.cyan(),
        status,
        job.job_type,
        job.created_on.format("%Y-%m-%d %H:%M:%S UTC")
    );

    if let Some(completed) = &job.completed_on {
        output.push_str(&format!(
            "\nCompleted: {}",
            completed.format("%Y-%m-%d %H:%M:%S UTC")
        ));
    }

    if let Some(duration) = job.duration_seconds {
        output.push_str(&format!("\nDuration:  {:.2}s", duration));
    }

    if let Some(language) = &job.language {
        output.push_str(&format!("\nLanguage:  {}", language));
    }

    if let Some(failure) = &job.failure {
        output.push_str(&format!("\nError:     {}", failure.red()));
    }

    output
}

/// Format a list of jobs
pub fn format_job_list(jobs: &[Job], format: OutputFormat) -> String {
    match format {
        OutputFormat::Json => serde_json::to_string_pretty(jobs).unwrap_or_default(),
        _ => {
            if jobs.is_empty() {
                return "No jobs found.".to_string();
            }

            let mut output = format!(
                "{:<36} {:<12} {:<10} {:<20}\n",
                "JOB ID", "STATUS", "TYPE", "CREATED"
            );
            output.push_str(&"-".repeat(80));
            output.push('\n');

            for job in jobs {
                let status = match job.status {
                    JobStatus::InProgress => "in_progress".yellow().to_string(),
                    JobStatus::Transcribed => "transcribed".green().to_string(),
                    JobStatus::Failed => "failed".red().to_string(),
                };

                output.push_str(&format!(
                    "{:<36} {:<12} {:<10} {:<20}\n",
                    job.id,
                    status,
                    format!("{:?}", job.job_type).to_lowercase(),
                    job.created_on.format("%Y-%m-%d %H:%M")
                ));
            }

            output
        }
    }
}

/// Format account info
pub fn format_account(account: &Account, format: OutputFormat) -> String {
    match format {
        OutputFormat::Json => serde_json::to_string_pretty(account).unwrap_or_default(),
        _ => {
            format!(
                "Email:           {}\n\
                 Plan:            {:?}\n\
                 Balance:         {:.2} minutes ({} seconds)\n\
                 Free Balance:    {} seconds",
                account.email.cyan(),
                account.plan,
                account.balance_minutes,
                account.balance_seconds,
                account.free_balance_seconds
            )
        }
    }
}

/// Print success message
pub fn print_success(message: &str) {
    println!("{} {}", "✓".green().bold(), message);
}

/// Print error message
pub fn print_error(message: &str) {
    eprintln!("{} {}", "✗".red().bold(), message);
}

/// Print info message
pub fn print_info(message: &str) {
    println!("{} {}", "ℹ".blue().bold(), message);
}
