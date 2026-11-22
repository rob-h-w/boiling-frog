#[macro_export]
macro_rules! set_margins {
    ($element_builder:expr, $margin:expr) => {
        $element_builder
            .margin_top($margin)
            .margin_bottom($margin)
            .margin_start($margin)
            .margin_end($margin)
    };
}

#[macro_export]
macro_rules! make_value_units_string {
    ($source:expr) => {{
        match $source.as_ref() {
            Ok(val) => {
                // https://docs.gtk.org/Pango/pango_markup.html
                format!(
                    "<span font_size='40000'>{} {:.0}{}</span>",
                    val.label, val.value, val.units
                )
            }
            // Show the user-facing error message (e.g. "fan monitoring is not
            // supported on this platform yet"). Never a call stack.
            Err(e) => e.to_string(),
        }
    }};
}
