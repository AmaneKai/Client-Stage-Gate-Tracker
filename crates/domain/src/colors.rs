use crate::enums::GanttRowStatus;

pub const TAG_COLORS: [&str; 18] = [
    "#EF4444", "#F97316", "#EAB308", "#84CC16", "#22C55E", "#06B6D4", "#6366F1", "#EC4899",
    "#8B5CF6", "#DC2626", "#EA580C", "#CA8A04", "#16A34A", "#0D9488", "#0284C7", "#4338CA",
    "#DB2777", "#7C3AED",
];

pub const AVATAR_PALETTE: [&str; 5] = ["#ffddb8", "#e2dfff", "#bbf7d0", "#fed7aa", "#c7d2fe"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastelStyle {
    pub bg: String,
    pub text: String,
    pub border: String,
}

pub fn get_pastel_style(hex: Option<&str>) -> PastelStyle {
    let clean = hex.unwrap_or("").trim().trim_start_matches('#');
    let normalized = if clean.len() == 3 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
        clean
            .chars()
            .flat_map(|c| [c, c])
            .collect::<String>()
            .to_ascii_uppercase()
    } else if clean.len() == 6 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
        clean.to_ascii_uppercase()
    } else {
        "94A3B8".to_string()
    };

    let r = u8::from_str_radix(&normalized[0..2], 16).unwrap_or(148);
    let g = u8::from_str_radix(&normalized[2..4], 16).unwrap_or(163);
    let b = u8::from_str_radix(&normalized[4..6], 16).unwrap_or(184);

    PastelStyle {
        bg: format!("rgba({r}, {g}, {b}, 0.12)"),
        text: format!("#{normalized}"),
        border: format!("rgba({r}, {g}, {b}, 0.25)"),
    }
}

pub fn avatar_color(id: &str) -> &'static str {
    let mut hash: u32 = 0;
    for b in id.bytes() {
        hash = hash.wrapping_mul(31).wrapping_add(b as u32);
    }
    AVATAR_PALETTE[(hash as usize) % AVATAR_PALETTE.len()]
}

pub fn department_badge_class(name: &str) -> &'static str {
    match name {
        "Project Owner" => "bg-red-100 text-red-950",
        "Project Team" => "bg-brand-500 text-brand-100",
        "Client Viewer" => "bg-blue-100 text-blue-900",
        "Finance Team" => "bg-green-100 text-green-800",
        _ => "bg-slate-100 text-slate-600",
    }
}

pub fn gantt_status_color(status: GanttRowStatus) -> &'static str {
    match status {
        GanttRowStatus::Completed => "color-mix(in oklch, var(--color-green-500) 78%, black)",
        GanttRowStatus::InProgress => "color-mix(in oklch, var(--color-primary) 82%, black)",
        GanttRowStatus::Upcoming => "var(--muted-foreground)",
    }
}
