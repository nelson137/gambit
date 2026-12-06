pub use self::bevy::*;

mod bevy;

#[cfg(test)]
mod test;
#[cfg(test)]
pub use test::*;

/// Define an alias trait with the given name, bounds, and optional type parameters, and a blanket
/// implementation for it.
///
/// This can be used to give a name to a set of trait bounds that must be repeated in multiple
/// locations. For example, the bounds on a struct's type parameters must be repeated on every
/// `impl` block, but an alias with a blanket implementation allows the set to be defined once and
/// reused in multiple places.
///
/// # Examples
///
/// ```rust
/// trait_bound_alias!(pub ConvertsTo<T>: Clone + Into<T>);
///
/// fn convert<T, U>(value: &T) -> U
/// where
///     T: ConvertsTo<U>,
/// {
///     value.clone().into()
/// }
/// ```
macro_rules! trait_bound_alias {
    ($vis:vis $name:ident < $($params:ident),+ > : $($bounds:tt)+) => {
        $vis trait $name<$($params),+>: $($bounds)+ {}
        impl<__T, $($params),+> $name<$($params),+> for __T where __T: $($bounds)+ {}
    };
    ($vis:vis $name:ident : $($bounds:tt)+) => {
        $vis trait $name : $($bounds)+ {}
        impl<__T> $name for __T where __T: $($bounds)+ {}
    };
}
pub(crate) use trait_bound_alias;
