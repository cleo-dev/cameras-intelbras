//! Estado da visualização: grade (1, 4, 9) com páginas, ou uma câmera ampliada.

use nvr_api::Subtype;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GridSize {
    One,
    Four,
    #[default]
    Nine,
}

impl GridSize {
    pub fn cells(self) -> usize {
        match self {
            GridSize::One => 1,
            GridSize::Four => 4,
            GridSize::Nine => 9,
        }
    }

    pub fn cols(self) -> usize {
        match self {
            GridSize::One => 1,
            GridSize::Four => 2,
            GridSize::Nine => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub grid: GridSize,
    pub page: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Grid(Layout),
    /// Câmera ampliada (duplo clique); `back` é a grade para onde o Esc volta.
    Single {
        channel: u32,
        back: Layout,
    },
}

impl View {
    pub fn new(grid: GridSize, page: usize) -> Self {
        View::Grid(Layout { grid, page })
    }

    /// Grade atual, ou a grade para onde a câmera ampliada volta.
    pub fn layout(&self) -> Layout {
        match *self {
            View::Grid(l) => l,
            View::Single { back, .. } => back,
        }
    }

    pub fn is_single(&self) -> bool {
        matches!(self, View::Single { .. })
    }

    pub fn enlarge(&mut self, channel: u32) {
        *self = View::Single {
            channel,
            back: self.layout(),
        };
    }

    /// Esc: volta da câmera ampliada para a grade anterior. Devolve false se já estava na grade.
    pub fn back(&mut self) -> bool {
        match *self {
            View::Single { back, .. } => {
                *self = View::Grid(back);
                true
            }
            View::Grid(_) => false,
        }
    }

    pub fn set_grid(&mut self, grid: GridSize) {
        *self = View::Grid(Layout { grid, page: 0 });
    }

    pub fn page_count(&self, n_channels: usize) -> usize {
        n_channels.div_ceil(self.layout().grid.cells()).max(1)
    }

    pub fn change_page(&mut self, delta: isize, n_channels: usize) {
        if let View::Grid(l) = self {
            let pages = n_channels.div_ceil(l.grid.cells()).max(1) as isize;
            l.page = (l.page as isize + delta).rem_euclid(pages) as usize;
        }
    }

    /// Canais nas células visíveis, em ordem. `None` = célula vazia.
    pub fn cells(&self, visible: &[u32]) -> Vec<Option<u32>> {
        match *self {
            View::Single { channel, .. } => vec![Some(channel)],
            View::Grid(l) => {
                let n = l.grid.cells();
                let page = l.page.min(self.page_count(visible.len()) - 1);
                (0..n).map(|i| visible.get(page * n + i).copied()).collect()
            }
        }
    }

    /// RF04: grade usa o stream extra; uma câmera ocupando a tela toda usa o principal.
    pub fn subtype(&self) -> Subtype {
        match self {
            View::Single { .. } => Subtype::Main,
            View::Grid(l) if l.grid == GridSize::One => Subtype::Main,
            View::Grid(_) => Subtype::Extra,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enlarge_and_back_restore_grid_and_page() {
        let mut v = View::new(GridSize::Four, 1);
        v.enlarge(6);
        assert_eq!(v.subtype(), Subtype::Main);
        assert_eq!(v.cells(&[1, 2, 3]), vec![Some(6)]);
        assert!(v.back());
        assert_eq!(v, View::new(GridSize::Four, 1));
        assert_eq!(v.subtype(), Subtype::Extra);
        assert!(!v.back());
    }

    #[test]
    fn nine_grid_shows_eight_channels() {
        let v = View::new(GridSize::Nine, 0);
        let chans: Vec<u32> = (1..=8).collect();
        let cells = v.cells(&chans);
        assert_eq!(cells.len(), 9);
        assert_eq!(cells.iter().flatten().count(), 8);
        assert_eq!(cells[8], None);
    }

    #[test]
    fn pages_wrap_around() {
        let chans: Vec<u32> = (1..=8).collect();
        let mut v = View::new(GridSize::Four, 0);
        assert_eq!(v.page_count(8), 2);
        v.change_page(1, 8);
        assert_eq!(v.cells(&chans), vec![Some(5), Some(6), Some(7), Some(8)]);
        v.change_page(1, 8);
        assert_eq!(v.layout().page, 0);
        v.change_page(-1, 8);
        assert_eq!(v.layout().page, 1);
    }

    #[test]
    fn page_clamped_when_channels_shrink() {
        let v = View::new(GridSize::Four, 5);
        assert_eq!(v.cells(&[1, 2]), vec![Some(1), Some(2), None, None]);
    }

    #[test]
    fn single_grid_uses_main_stream() {
        assert_eq!(View::new(GridSize::One, 0).subtype(), Subtype::Main);
        assert_eq!(View::new(GridSize::Nine, 0).subtype(), Subtype::Extra);
    }
}
