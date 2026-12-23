//! Scenarios and the command line's option parsing (Java package `chronos.app`), ported one command at a time.

pub mod accept_run;
#[cfg(test)]
mod accept_run_tests;
pub mod axis_check;
pub mod campaign_run;
#[cfg(test)]
mod campaign_run_tests;
pub mod catalog;
pub mod catch_up;
#[cfg(test)]
mod catch_up_tests;
pub mod client;
pub mod client_metrics;
pub mod corpus_run;
pub mod differential_run;
#[cfg(test)]
mod differential_run_tests;
pub mod drift;
pub mod envelope_run;
#[cfg(test)]
mod envelope_run_tests;
pub mod experiments;
pub mod explore_run;
#[cfg(test)]
mod explore_run_tests;
pub mod files;
pub mod flood;
pub mod handover;
#[cfg(test)]
mod handover_tests;
pub mod lab;
pub mod lab_terminal;
pub mod membership;
#[cfg(test)]
mod membership_tests;
pub mod options;
pub mod partition;
pub mod pipeline;
#[cfg(test)]
mod pipeline_tests;
pub mod power_loss;
#[cfg(test)]
mod power_loss_tests;
pub mod raft;
pub mod read_back;
#[cfg(test)]
mod read_back_tests;
pub mod readers;
#[cfg(test)]
mod readers_tests;
pub mod replicate;
pub mod report;
#[cfg(test)]
mod report_tests;
pub mod run_commands;
pub mod run_file;
pub mod scenario_run;
#[cfg(test)]
mod scenario_run_tests;
pub mod sessions;
pub mod stale_leader;
pub mod stale_read;
#[cfg(test)]
mod stale_read_tests;
pub mod strict;
