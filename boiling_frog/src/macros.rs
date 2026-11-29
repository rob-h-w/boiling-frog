#[macro_export]
macro_rules! set_margins {
    ($element_builder:expr, $margin:expr) => {
        $element_builder
            .margin_top($margin.into())
            .margin_bottom($margin.into())
            .margin_start($margin.into())
            .margin_end($margin.into())
    };
}

#[macro_export]
macro_rules! const_max {
    ($a:expr, $b:expr) => {{ if $a > $b { $a } else { $b } }};
}

#[macro_export]
macro_rules! const_min {
    ($a:expr, $b:expr) => {{ if $a < $b { $a } else { $b } }};
}

#[macro_export]
macro_rules! reverse_addends {
    ($left:ident, $right:ident, $out:ident) => {
        impl Add<$right> for $left {
            type Output = $out;
            fn add(self, rhs: $right) -> $out {
                rhs + self
            }
        }
    };
}

#[macro_export]
macro_rules! reverse_multiplicands {
    ($left:ident, $right:ident, $out:ident) => {
        impl Mul<$right> for $left {
            type Output = $out;
            fn mul(self, rhs: $right) -> $out {
                rhs * self
            }
        }
    };
}

#[macro_export]
macro_rules! unit_type {
    ($(#[$meta:meta])* Relative(f64)) => {
        unit_type! { common Relative(f64) }
        unit_type! { relative_ops Relative }
    };
    ($(#[$meta:meta])* $name:ident($inner:ty)) => {
        unit_type! { common $(#[$meta])* $name($inner) }
    };
    (common $(#[$meta:meta])* $name:ident($inner:ty)) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
        pub struct $name($inner);

        impl $name {
            pub const ZERO: Self = Self::new(0 as $inner);
            pub const fn new(value: $inner) -> Self { Self(value) }
            pub const fn get(&self) -> $inner { self.0 }
            pub const fn max(self, other: Self) -> Self { if self.0 > other.0 { self } else { other } }
            pub const fn min(self, other: Self) -> Self { if self.0 < other.0 { self } else { other } }
        }

        impl UnitType for $name {}

        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(formatter)
            }
        }

        impl From<$name> for $inner {
            fn from(value: $name) -> $inner { value.0 }
        }

        impl Add<$name> for $name {
            type Output = $name;

            fn add(self, rhs: $name) -> Self::Output {
                $name::new(self.get() + rhs.get())
            }
        }

        impl Sub<$name> for $name {
            type Output = $name;

            fn sub(self, rhs: Self) -> Self::Output {
                $name::new(self.get() - rhs.get())
            }
        }
    };
    (float $(#[$meta:meta])* $name:ident) => {
        impl Mul<Relative> for $name {
            type Output = $name;

            fn mul(self, rhs: Relative) -> Self::Output {
                $name::new(self.get() * rhs.get())
            }
        }

        impl Div<Relative> for $name {
            type Output = $name;

            fn div(self, rhs: Relative) -> Self::Output {
                $name::new(self.get() / rhs.get())
            }
        }

        impl Div<$name> for $name {
            type Output = Relative;

            fn div(self, rhs: $name) -> Self::Output {
                Relative::new(self.get() / rhs.get())
            }
        }

        reverse_multiplicands!(Relative, $name, $name);
    };
    (relative_ops $name:ident) => {
        impl Mul for $name {
            type Output = Self;

            fn mul(self, rhs: Self) -> Self::Output {
                Self::new(self.get() * rhs.get())
            }
        }

        impl Div for $name {
            type Output = Self;

            fn div(self, rhs: Self) -> Self::Output {
                Self::new(self.get() / rhs.get())
            }
        }
    };
}

pub trait UnitType {}

#[macro_export]
macro_rules! typed {
    ($(#$meta:meta)* $vis:vis $name:ident: $tp:ident = $v:expr) => {
        $vis const $name: $tp = $tp::new($v);
    }
}
