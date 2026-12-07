/// Shared Calm-Snappy motion durations across Pane's GTK4 UI.
///
/// Structural transitions (Welcome steps, preview reveal, Settings section
/// crossfades, Welcome <-> Browser switch, FindBar reveal) share one rhythm;
/// CSS micro-interactions use matching 180ms `ease-out` curves.
pub const STRUCTURAL_MS: u32 = 220;
