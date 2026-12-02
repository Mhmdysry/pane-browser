use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const MAX_SPLIT_PANES: usize = 4;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SplitAxis {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TabSplit {
    pub id: Uuid,
    pub space_id: Uuid,
    pub tabs: Vec<Uuid>,
    #[serde(default)]
    pub axis: SplitAxis,
    #[serde(default)]
    pub sizes: Vec<f64>,
    #[serde(default)]
    pub focused: Option<Uuid>,
}

impl TabSplit {
    pub fn new(space_id: Uuid, tabs: Vec<Uuid>, axis: SplitAxis) -> Option<Self> {
        let mut seen = HashSet::new();
        let tabs: Vec<_> = tabs
            .into_iter()
            .filter(|tab_id| seen.insert(*tab_id))
            .take(MAX_SPLIT_PANES)
            .collect();
        if tabs.len() < 2 {
            return None;
        }
        Some(Self {
            id: Uuid::new_v4(),
            space_id,
            sizes: Self::even_sizes(tabs.len()),
            focused: tabs.first().copied(),
            tabs,
            axis,
        })
    }

    pub fn even_sizes(count: usize) -> Vec<f64> {
        vec![1.0 / count as f64; count]
    }

    pub fn min_share(count: usize) -> f64 {
        if count <= 2 {
            0.2
        } else {
            0.1
        }
    }

    pub fn clamp_sizes(sizes: &[f64]) -> Vec<f64> {
        match sizes.len() {
            0 => return Vec::new(),
            1 => return vec![1.0],
            2 => {
                let first = if sizes[0].is_finite() {
                    sizes[0].clamp(0.2, 0.8)
                } else {
                    0.5
                };
                return vec![first, 1.0 - first];
            }
            _ => {}
        }

        let mut result: Vec<f64> = sizes
            .iter()
            .map(|size| {
                if size.is_finite() && *size > 0.0 {
                    *size
                } else {
                    1.0
                }
            })
            .collect();
        let total: f64 = result.iter().sum();
        for size in &mut result {
            *size /= total;
        }

        let minimum = Self::min_share(result.len());
        let mut deficit = 0.0;
        for size in &mut result {
            if *size < minimum {
                deficit += minimum - *size;
                *size = minimum;
            }
        }

        if deficit > 0.0 {
            let available: f64 = result.iter().map(|size| (size - minimum).max(0.0)).sum();
            if available > 0.0 {
                for size in &mut result {
                    let excess = (*size - minimum).max(0.0);
                    if excess > 0.0 {
                        *size -= deficit * excess / available;
                    }
                }
            }
        }

        let sum: f64 = result.iter().sum();
        if let Some((index, _)) = result
            .iter()
            .enumerate()
            .max_by(|(_, left), (_, right)| left.total_cmp(right))
        {
            result[index] += 1.0 - sum;
        }
        result
    }

    pub fn is_full(&self) -> bool {
        self.tabs.len() >= MAX_SPLIT_PANES
    }

    pub fn contains(&self, tab_id: Uuid) -> bool {
        self.tabs.contains(&tab_id)
    }

    pub fn partner(&self, tab_id: Uuid) -> Option<Uuid> {
        let index = self.tabs.iter().position(|id| *id == tab_id)?;
        if self.tabs.len() < 2 {
            return None;
        }
        self.tabs
            .get(index + 1)
            .or_else(|| {
                index
                    .checked_sub(1)
                    .and_then(|previous| self.tabs.get(previous))
            })
            .copied()
    }

    pub fn insert_pane(&mut self, tab_id: Uuid, beside: Option<Uuid>) -> bool {
        if self.is_full() || self.contains(tab_id) {
            return false;
        }
        let index = beside
            .and_then(|id| self.tabs.iter().position(|tab| *tab == id))
            .map_or(self.tabs.len(), |index| index + 1);
        self.tabs.insert(index, tab_id);
        self.sizes = Self::even_sizes(self.tabs.len());
        self.focused = Some(tab_id);
        true
    }

    pub fn remove_pane(&mut self, tab_id: Uuid) -> bool {
        let Some(index) = self.tabs.iter().position(|id| *id == tab_id) else {
            return false;
        };
        let partner = self.partner(tab_id);
        self.tabs.remove(index);
        if index < self.sizes.len() {
            self.sizes.remove(index);
        }
        self.sizes = Self::clamp_sizes(&self.sizes);
        if self.focused == Some(tab_id) {
            self.focused = partner;
        }
        self.tabs.len() >= 2
    }

    pub fn set_sizes(&mut self, sizes: &[f64]) {
        if sizes.len() == self.tabs.len() {
            self.sizes = Self::clamp_sizes(sizes);
        }
    }

    pub fn toggle_axis(&mut self) {
        self.axis = match self.axis {
            SplitAxis::Horizontal => SplitAxis::Vertical,
            SplitAxis::Vertical => SplitAxis::Horizontal,
        };
    }

    pub fn cycle_focus(&mut self, delta: isize) -> Option<Uuid> {
        if self.tabs.is_empty() {
            return None;
        }
        let current = self
            .focused
            .and_then(|focused| self.tabs.iter().position(|tab| *tab == focused))
            .unwrap_or(0);
        let len = self.tabs.len() as isize;
        let focused = self.tabs[(current as isize + delta).rem_euclid(len) as usize];
        self.focused = Some(focused);
        Some(focused)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SplitStore {
    splits: Vec<TabSplit>,
}

impl SplitStore {
    pub fn from_restored(mut splits: Vec<TabSplit>, valid_tabs: &HashSet<Uuid>) -> Self {
        let mut claimed = HashSet::new();
        for split in &mut splits {
            let mut unique = HashSet::new();
            split.tabs.retain(|tab| {
                valid_tabs.contains(tab) && !claimed.contains(tab) && unique.insert(*tab)
            });
            split.tabs.truncate(MAX_SPLIT_PANES);
            claimed.extend(split.tabs.iter().copied());
            if split.sizes.len() != split.tabs.len() {
                split.sizes = TabSplit::even_sizes(split.tabs.len());
            } else {
                split.sizes = TabSplit::clamp_sizes(&split.sizes);
            }
            if !split.focused.is_some_and(|tab| split.tabs.contains(&tab)) {
                split.focused = split.tabs.first().copied();
            }
        }
        splits.retain(|split| split.tabs.len() >= 2);
        Self { splits }
    }

    pub fn all(&self) -> &[TabSplit] {
        &self.splits
    }

    pub fn split_for_tab(&self, tab_id: Uuid) -> Option<&TabSplit> {
        self.splits.iter().find(|split| split.contains(tab_id))
    }

    pub fn split_for_tab_mut(&mut self, tab_id: Uuid) -> Option<&mut TabSplit> {
        self.splits.iter_mut().find(|split| split.contains(tab_id))
    }

    pub fn split_by_id_mut(&mut self, split_id: Uuid) -> Option<&mut TabSplit> {
        self.splits.iter_mut().find(|split| split.id == split_id)
    }

    pub fn add_or_split(
        &mut self,
        space_id: Uuid,
        anchor_tab: Uuid,
        new_tab: Uuid,
        axis: SplitAxis,
    ) -> Option<Uuid> {
        self.remove_tab(new_tab);
        if let Some(split) = self
            .splits
            .iter_mut()
            .find(|split| split.space_id == space_id && split.contains(anchor_tab))
        {
            return split
                .insert_pane(new_tab, Some(anchor_tab))
                .then_some(split.id);
        }
        let mut split = TabSplit::new(space_id, vec![anchor_tab, new_tab], axis)?;
        split.focused = Some(new_tab);
        let id = split.id;
        self.splits.push(split);
        Some(id)
    }

    pub fn remove_tab(&mut self, tab_id: Uuid) -> Option<Uuid> {
        let index = self
            .splits
            .iter()
            .position(|split| split.contains(tab_id))?;
        let partner = self.splits[index].partner(tab_id);
        let remains = self.splits[index].remove_pane(tab_id);
        if !remains {
            self.splits.remove(index);
        }
        partner
    }

    pub fn remove_space(&mut self, space_id: Uuid) {
        self.splits.retain(|split| split.space_id != space_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_supports_up_to_four_panes_and_rejects_fifth() {
        let space = Uuid::new_v4();
        let tabs: Vec<_> = (0..5).map(|_| Uuid::new_v4()).collect();
        let mut split = TabSplit::new(space, tabs[..2].to_vec(), SplitAxis::Horizontal).unwrap();
        assert!(split.insert_pane(tabs[2], Some(tabs[1])));
        assert!(split.insert_pane(tabs[3], None));
        assert!(split.is_full());
        assert!(!split.insert_pane(tabs[4], None));
        assert_eq!(split.tabs.len(), MAX_SPLIT_PANES);
    }

    #[test]
    fn removing_pane_renormalizes_sizes_and_dissolves_below_two() {
        let space = Uuid::new_v4();
        let tabs: Vec<_> = (0..3).map(|_| Uuid::new_v4()).collect();
        let mut split = TabSplit::new(space, tabs.clone(), SplitAxis::Horizontal).unwrap();
        split.set_sizes(&[0.6, 0.3, 0.1]);
        assert!(split.remove_pane(tabs[1]));
        assert_eq!(split.tabs.len(), 2);
        assert!((split.sizes.iter().sum::<f64>() - 1.0).abs() < 1e-6);
        assert!(!split.remove_pane(tabs[0]));
        assert_eq!(split.tabs, vec![tabs[2]]);
    }

    #[test]
    fn clamp_sizes_enforces_minimum_shares_and_sums_to_one() {
        for sizes in [&[0.98, 0.01, 0.01][..], &[f64::NAN, -2.0, 0.0, 1.0][..]] {
            let clamped = TabSplit::clamp_sizes(sizes);
            assert!(clamped.iter().all(|size| *size >= 0.1 - 1e-6));
            assert!((clamped.iter().sum::<f64>() - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn cycle_focus_and_toggle_axis_work() {
        let mut split = TabSplit::new(
            Uuid::new_v4(),
            vec![Uuid::new_v4(), Uuid::new_v4()],
            SplitAxis::Horizontal,
        )
        .unwrap();
        let first = split.tabs[0];
        let second = split.tabs[1];
        assert_eq!(split.cycle_focus(1), Some(second));
        assert_eq!(split.cycle_focus(1), Some(first));
        split.toggle_axis();
        assert_eq!(split.axis, SplitAxis::Vertical);
    }

    #[test]
    fn from_restored_prunes_missing_tabs_and_dissolves_orphans() {
        let space = Uuid::new_v4();
        let tabs: Vec<_> = (0..3).map(|_| Uuid::new_v4()).collect();
        let split = TabSplit::new(space, tabs.clone(), SplitAxis::Vertical).unwrap();
        let store = SplitStore::from_restored(vec![split], &HashSet::from([tabs[0], tabs[2]]));
        assert_eq!(store.all()[0].tabs, vec![tabs[0], tabs[2]]);

        let store = SplitStore::from_restored(store.all().to_vec(), &HashSet::from([tabs[0]]));
        assert!(store.all().is_empty());
    }

    #[test]
    fn restored_splits_claim_tabs_once_and_limit_panes() {
        let space = Uuid::new_v4();
        let tabs: Vec<_> = (0..7).map(|_| Uuid::new_v4()).collect();
        let first = TabSplit {
            id: Uuid::new_v4(),
            space_id: space,
            tabs: vec![tabs[0], tabs[1], tabs[2], tabs[3], tabs[4]],
            axis: SplitAxis::Horizontal,
            sizes: vec![0.2; 5],
            focused: Some(tabs[0]),
        };
        let second = TabSplit {
            id: Uuid::new_v4(),
            space_id: space,
            tabs: vec![tabs[2], tabs[3], tabs[4], tabs[5], tabs[6]],
            axis: SplitAxis::Vertical,
            sizes: vec![0.2; 5],
            focused: Some(tabs[2]),
        };
        let store = SplitStore::from_restored(vec![first, second], &tabs.iter().copied().collect());

        assert_eq!(store.all()[0].tabs, tabs[..4].to_vec());
        assert_eq!(store.all()[1].tabs, vec![tabs[4], tabs[5], tabs[6]]);
        assert_eq!(store.all().len(), 2);
    }
}
