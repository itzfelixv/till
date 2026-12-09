const BLOCKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// Render a slice of integer values as a compact Unicode block sparkline (`▁▂▃▄▅▆▇█`).
pub fn render_sparkline(values: &[i64]) -> String {
    if values.is_empty() {
        return String::new();
    }

    let min = *values.iter().min().unwrap();
    let max = *values.iter().max().unwrap();

    if min == max {
        let ch = if min == 0 { BLOCKS[0] } else { BLOCKS[3] };
        return std::iter::repeat_n(ch, values.len()).collect();
    }

    let span = (max as f64) - (min as f64);
    values
        .iter()
        .map(|&v| {
            let norm = ((v as f64) - (min as f64)) / span;
            let idx = (norm * 7.0).round().clamp(0.0, 7.0) as usize;
            BLOCKS[idx]
        })
        .collect()
}

/// Render a proportional horizontal bar of up to `max_width` blocks (`█`).
pub fn render_bar(value: i64, max_value: i64, max_width: usize) -> String {
    if value <= 0 || max_value <= 0 || max_width == 0 {
        return String::new();
    }
    let ratio = (value as f64) / (max_value as f64);
    let width = (ratio * (max_width as f64)).round().clamp(1.0, max_width as f64) as usize;
    std::iter::repeat_n('█', width).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparkline_handles_empty_constant_and_ramp() {
        assert_eq!(render_sparkline(&[]), "");
        assert_eq!(render_sparkline(&[0, 0, 0]), "▁▁▁");
        assert_eq!(render_sparkline(&[50, 50, 50]), "▄▄▄");
        assert_eq!(render_sparkline(&[0, 1, 2, 3, 4, 5, 6, 7]), "▁▂▃▄▅▆▇█");
        assert_eq!(render_sparkline(&[-100, 0, 100]), "▁▅█");
    }

    #[test]
    fn bar_scales_proportionally() {
        assert_eq!(render_bar(0, 100, 10), "");
        assert_eq!(render_bar(100, 100, 10), "██████████");
        assert_eq!(render_bar(50, 100, 10), "█████");
        assert_eq!(render_bar(1, 1000, 10), "█");
    }
}
