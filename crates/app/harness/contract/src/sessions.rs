use crate::{Asking, SessionStatus, ThreadRow};

impl SessionStatus {
    pub fn admits(self, row: &ThreadRow) -> bool {
        let asking = !row.closed && row.asking != Asking::Idle;
        match self {
            SessionStatus::Live => !row.closed,
            SessionStatus::Running => asking && row.held == 0,
            SessionStatus::Stuck => asking && row.held > 0,
            SessionStatus::Idle => !row.closed && !asking,
            SessionStatus::Closed => row.closed,
            SessionStatus::All => true,
        }
    }

    pub fn open_only(self) -> bool {
        !matches!(self, SessionStatus::Closed | SessionStatus::All)
    }
}
