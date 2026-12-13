pub(super) const COLUMN_ROWS: usize = crate::input::CANDIDATE_PAGE_SIZE;

/// Keep the viewport still until the selection crosses an edge.
fn visible_start(start: usize, span: usize, selected: usize) -> usize {
    if selected < start {
        selected
    } else if selected >= start + span {
        selected + 1 - span
    } else {
        start
    }
}

/// One logical column means column-first; otherwise `columns` is the horizontal row width.
pub(super) fn grid_window(
    count: usize,
    selected: Option<usize>,
    start: usize,
    max_rows: usize,
    columns: usize,
) -> (usize, usize, usize) {
    let vertical = columns == 1;
    let columns = if vertical {
        crate::input::GRID_COLUMNS
    } else {
        columns
    };
    if vertical {
        let total_rows = count.clamp(1, COLUMN_ROWS);
        let rows = max_rows.clamp(1, total_rows);
        let mut column =
            (start / COLUMN_ROWS).min(count.div_ceil(COLUMN_ROWS).saturating_sub(columns));
        let mut top = (start % COLUMN_ROWS).min(total_rows - rows);
        if let Some(index) = selected {
            let (col, row) = (index / COLUMN_ROWS, index % COLUMN_ROWS);
            column = visible_start(column, columns, col);
            top = visible_start(top, rows, row);
        }
        // A shortened window keeps the same visible rows in each column.
        return (
            column * COLUMN_ROWS + top,
            ((column + columns) * COLUMN_ROWS).min(count),
            rows,
        );
    }
    let total = count.div_ceil(columns);
    let rows = max_rows.clamp(1, total.max(1));
    let mut top = (start / columns).min(total.saturating_sub(rows));
    if let Some(row) = selected.map(|i| i / columns) {
        top = visible_start(top, rows, row);
    }
    (top * columns, ((top + rows) * columns).min(count), rows)
}

#[cfg(test)]
mod tests {
    use super::grid_window;
    #[test]
    fn the_grid_window_keeps_whole_rows_and_the_selection_visible() {
        assert_eq!(
            grid_window(45, Some(0), 0, 20, 3),
            (0, 45, 15),
            "everything fits"
        );
        assert_eq!(
            grid_window(44, Some(43), 0, 20, 3),
            (0, 44, 15),
            "a short last row"
        );
        assert_eq!(grid_window(45, Some(0), 0, 4, 3), (0, 12, 4));
        assert_eq!(
            grid_window(45, Some(12), 0, 4, 3),
            (3, 15, 4),
            "down scrolls one row"
        );
        assert_eq!(
            grid_window(45, Some(5), 3, 4, 3),
            (3, 15, 4),
            "inside: no movement"
        );
        assert_eq!(
            grid_window(45, Some(2), 3, 4, 3),
            (0, 12, 4),
            "up scrolls one row"
        );
        assert_eq!(grid_window(45, Some(44), 0, 4, 3), (33, 45, 4));
        assert_eq!(grid_window(44, Some(43), 0, 4, 3), (33, 44, 4));
        assert_eq!(
            grid_window(45, Some(20), 0, 0, 3),
            (18, 21, 1),
            "always one row"
        );
        assert_eq!(
            grid_window(9, None, 6, 20, 3),
            (0, 9, 3),
            "a stale start is clamped"
        );
        assert_eq!(
            grid_window(45, Some(0), 0, 20, 9),
            (0, 45, 5),
            "a horizontal row holds one page"
        );
        assert_eq!(
            grid_window(45, Some(44), 0, 4, 9),
            (9, 45, 4),
            "horizontal scrolling keeps whole pages"
        );
        assert_eq!(
            grid_window(45, Some(9), 0, 20, 1),
            (0, 27, 9),
            "the original page is the first column"
        );
        assert_eq!(
            grid_window(45, Some(30), 0, 20, 1),
            (9, 36, 9),
            "later columns remain visible"
        );
        assert_eq!(
            grid_window(45, Some(44), 0, 4, 1),
            (23, 45, 4),
            "a short work area scrolls rows and columns"
        );
        assert_eq!(
            grid_window(5, Some(4), 0, 20, 1),
            (0, 5, 5),
            "a short list uses one column"
        );
    }
}
