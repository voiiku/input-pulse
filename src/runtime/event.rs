/// Describes observable progress during an input-pulse run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunEvent {
    /// The command contains characters that can be interpreted by shells or
    /// terminal sessions.
    CommandSafetyWarning {
        characters: Vec<char>,
    },
    /// Clipboard content will be sent to each matching target, including any
    /// newlines and control characters it contains.
    ClipboardSafetyWarning,
    Started,
    NoTargetFound,
    MatchingTargets {
        count: usize,
        interval_seconds: u64,
    },
    Target {
        name: String,
    },
    CommandStarted,
    CommandComplete,
    /// A target worker has started in parallel mode.
    /// Indexes are zero-based and unique within a cycle, even for identical names.
    ParallelTargetStarted {
        index: usize,
        name: String,
    },
    /// A target's input was dispatched in parallel mode.
    ParallelTargetComplete {
        index: usize,
        name: String,
    },
    /// A target's parallel dispatch or worker creation failed.
    /// Other targets may still be processed.
    ParallelTargetFailed {
        index: usize,
        name: String,
        error: String,
    },
    ExecutionCount {
        count: u32,
        interval_seconds: u64,
    },
    Waiting {
        elapsed_seconds: u64,
        interval_seconds: u64,
    },
}
