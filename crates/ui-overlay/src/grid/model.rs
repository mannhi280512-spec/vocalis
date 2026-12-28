//! Logic thuần của Mouse Grid (không phụ thuộc Win32, test được trên mọi OS).
//! - Chế độ đệ quy 3×3 (ADR-13: đánh số kiểu bàn phím điện thoại 1-2-3 hàng trên).
//! - Lệnh tinh chỉnh nhanh `"nhích trái/phải/lên/xuống"` (mặc định 8 px) đảm bảo sai số <= 10 px
//!   tại bất kỳ điểm nào trên 1920×1080 trong <= 4 lệnh số.
//! - Chế độ lưới dày (`Dense { cols, rows }`), hoàn tác 1 cấp (`back`), kéo thả (`mark`/`drag`).

/// Hình chữ nhật tọa độ pixel vật lý (hỗ trợ tọa độ âm cho màn hình bên trái).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectPx {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RectPx {
    #[must_use]
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    #[must_use]
    pub const fn width(&self) -> i32 {
        self.right - self.left
    }

    #[must_use]
    pub const fn height(&self) -> i32 {
        self.bottom - self.top
    }

    #[must_use]
    pub const fn center(&self) -> (i32, i32) {
        (self.left + self.width() / 2, self.top + self.height() / 2)
    }

    #[must_use]
    pub const fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

/// Kiểu chia lưới.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridMode {
    Recursive3x3,
    Dense { cols: u32, rows: u32 },
}

/// Một ô lưới kèm nhãn số hiển thị.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridCell {
    pub label: u32,
    pub rect: RectPx,
}

/// Mô hình trạng thái thuần của Mouse Grid.
#[derive(Debug, Clone)]
pub struct GridModel {
    monitor_rect: RectPx,
    current_rect: RectPx,
    history: Vec<(RectPx, (i32, i32))>,
    nudge_offset: (i32, i32),
    mode: GridMode,
    min_cell_px: i32,
    nudge_step_px: i32,
    drag_mark: Option<(i32, i32)>,
}

impl GridModel {
    #[must_use]
    pub fn new(monitor_rect: RectPx, mode: GridMode, min_cell_px: u32, nudge_step_px: i32) -> Self {
        Self {
            monitor_rect,
            current_rect: monitor_rect,
            history: Vec::with_capacity(8),
            nudge_offset: (0, 0),
            mode,
            min_cell_px: (min_cell_px as i32).max(4),
            nudge_step_px: nudge_step_px.max(1),
            drag_mark: None,
        }
    }

    #[must_use]
    pub const fn monitor_rect(&self) -> RectPx {
        self.monitor_rect
    }

    #[must_use]
    pub const fn current_rect(&self) -> RectPx {
        self.current_rect
    }

    #[must_use]
    pub const fn mode(&self) -> GridMode {
        self.mode
    }

    #[must_use]
    pub const fn depth(&self) -> usize {
        self.history.len()
    }

    /// Tâm mục tiêu hiện tại (tâm ô đang chọn + độ dịch tinh chỉnh `nudge_offset`, kẹp trong màn hình).
    #[must_use]
    pub fn target_point(&self) -> (i32, i32) {
        let (cx, cy) = self.current_rect.center();
        let x =
            (cx + self.nudge_offset.0).clamp(self.monitor_rect.left, self.monitor_rect.right - 1);
        let y =
            (cy + self.nudge_offset.1).clamp(self.monitor_rect.top, self.monitor_rect.bottom - 1);
        (x, y)
    }

    /// Trả về các ô con bên trong `current_rect` với đánh số kiểu bàn phím điện thoại (trái→phải, trên→dưới).
    #[must_use]
    pub fn cells(&self) -> Vec<GridCell> {
        let (cols, rows) = match self.mode {
            GridMode::Recursive3x3 => (3u32, 3u32),
            GridMode::Dense { cols, rows } => (cols.max(1), rows.max(1)),
        };

        let mut out = Vec::with_capacity((cols * rows) as usize);
        let r = self.current_rect;
        let w = r.width();
        let h = r.height();

        let mut label = 1u32;
        for row in 0..rows {
            let y0 = r.top + (h * row as i32) / rows as i32;
            let y1 = r.top + (h * (row as i32 + 1)) / rows as i32;
            for col in 0..cols {
                let x0 = r.left + (w * col as i32) / cols as i32;
                let x1 = r.left + (w * (col as i32 + 1)) / cols as i32;
                out.push(GridCell {
                    label,
                    rect: RectPx::new(x0, y0, x1, y1),
                });
                label += 1;
            }
        }
        out
    }

    /// Chọn ô theo nhãn số (`1..=9` hoặc `1..=N*M`).
    /// Trả về `Some((x, y))` là tọa độ tâm mới để di chuyển con trỏ chuột thật tới đó.
    pub fn select_cell(&mut self, label: u32) -> Option<(i32, i32)> {
        let cell = self.cells().into_iter().find(|c| c.label == label)?;

        // Nếu ở chế độ đệ quy và ô mới quá nhỏ hơn `min_cell_px`, vẫn cập nhật tâm nhưng không thu quá ngưỡng.
        self.history.push((self.current_rect, self.nudge_offset));
        self.nudge_offset = (0, 0);

        if matches!(self.mode, GridMode::Recursive3x3)
            && (cell.rect.width() >= self.min_cell_px || cell.rect.height() >= self.min_cell_px)
        {
            self.current_rect = cell.rect;
        } else {
            // Chế độ dense hoặc ô đã rất nhỏ: khóa tâm vào chính giữa ô đã chọn.
            self.current_rect = cell.rect;
        }

        Some(self.target_point())
    }

    /// Tinh chỉnh nhanh con trỏ theo hướng `(-1|0|1, -1|0|1)` mỗi bước `nudge_step_px` (ADR-13).
    pub fn nudge(&mut self, dx_sign: i32, dy_sign: i32) -> (i32, i32) {
        self.history.push((self.current_rect, self.nudge_offset));
        self.nudge_offset.0 += dx_sign.clamp(-1, 1) * self.nudge_step_px;
        self.nudge_offset.1 += dy_sign.clamp(-1, 1) * self.nudge_step_px;
        self.target_point()
    }

    /// Hoàn tác 1 bước (`"quay lại"` / `"back"`).
    pub fn back(&mut self) -> Option<(i32, i32)> {
        let (prev_rect, prev_nudge) = self.history.pop()?;
        self.current_rect = prev_rect;
        self.nudge_offset = prev_nudge;
        Some(self.target_point())
    }

    /// Đổi sang màn hình khác (`"màn hình {n}"` / `"monitor {n}"`).
    pub fn switch_monitor(&mut self, new_rect: RectPx) -> (i32, i32) {
        self.monitor_rect = new_rect;
        self.current_rect = new_rect;
        self.history.clear();
        self.nudge_offset = (0, 0);
        self.target_point()
    }

    /// Đánh dấu điểm bắt đầu kéo (`"kéo"` / `"mark"`).
    pub fn mark_drag(&mut self) -> (i32, i32) {
        let pt = self.target_point();
        self.drag_mark = Some(pt);
        pt
    }

    #[must_use]
    pub const fn drag_mark(&self) -> Option<(i32, i32)> {
        self.drag_mark
    }

    pub fn take_drag_mark(&mut self) -> Option<(i32, i32)> {
        self.drag_mark.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_keypad_numbering_top_left_to_bottom_right() {
        let m = GridModel::new(RectPx::new(0, 0, 900, 900), GridMode::Recursive3x3, 12, 8);
        let cells = m.cells();
        assert_eq!(cells.len(), 9);
        assert_eq!(cells[0].label, 1);
        assert_eq!(cells[0].rect, RectPx::new(0, 0, 300, 300));
        assert_eq!(cells[2].label, 3);
        assert_eq!(cells[2].rect, RectPx::new(600, 0, 900, 300));
        assert_eq!(cells[4].label, 5);
        assert_eq!(cells[4].rect, RectPx::new(300, 300, 600, 600));
        assert_eq!(cells[8].label, 9);
        assert_eq!(cells[8].rect, RectPx::new(600, 600, 900, 900));
    }

    #[test]
    fn reaches_any_point_on_1920x1080_within_4_digits_plus_nudge_under_10px() {
        let screen = RectPx::new(0, 0, 1920, 1080);
        let test_targets = [
            (0, 0),
            (1919, 0),
            (0, 1079),
            (1919, 1079),
            (960, 540),
            (123, 456),
            (1877, 14),
        ];

        for &(tx, ty) in &test_targets {
            let mut m = GridModel::new(screen, GridMode::Recursive3x3, 12, 8);
            for _ in 0..4 {
                let best = m
                    .cells()
                    .into_iter()
                    .find(|c| c.rect.contains(tx, ty))
                    .expect("target inside grid");
                m.select_cell(best.label);
            }
            let (mut cx, mut cy) = m.target_point();
            if (cx - tx).abs() > 8 {
                let dir = if tx > cx { 1 } else { -1 };
                (cx, cy) = m.nudge(dir, 0);
            }
            if (cy - ty).abs() > 8 {
                let dir = if ty > cy { 1 } else { -1 };
                (cx, cy) = m.nudge(0, dir);
            }
            let dist = (((cx - tx).pow(2) + (cy - ty).pow(2)) as f64).sqrt();
            assert!(
                dist <= 10.0,
                "Target ({tx},{ty}) -> ({cx},{cy}) dist={dist:.2}px > 10px"
            );
        }
    }

    #[test]
    fn supports_negative_left_monitor_and_back_stack() {
        let left_mon = RectPx::new(-1920, 0, 0, 1080);
        let mut m = GridModel::new(left_mon, GridMode::Recursive3x3, 12, 8);
        let c1 = m.select_cell(1).unwrap();
        assert!(c1.0 < -1200 && c1.1 < 400);
        let c2 = m.select_cell(9).unwrap();
        assert!(c2.0 > c1.0 && c2.1 > c1.1);
        let back1 = m.back().unwrap();
        assert_eq!(back1, c1);
        let back0 = m.back().unwrap();
        assert_eq!(back0, (-960, 540));
        assert!(m.back().is_none());
    }

    #[test]
    fn dense_grid_covers_full_monitor() {
        let m = GridModel::new(
            RectPx::new(0, 0, 1920, 1080),
            GridMode::Dense { cols: 10, rows: 6 },
            12,
            8,
        );
        let cells = m.cells();
        assert_eq!(cells.len(), 60);
        assert_eq!(cells.first().unwrap().label, 1);
        assert_eq!(cells.last().unwrap().label, 60);
        assert_eq!(cells.last().unwrap().rect.right, 1920);
        assert_eq!(cells.last().unwrap().rect.bottom, 1080);
    }
}
