//! Symbol resolution trait and concrete implementations.
//!
//! Resolvers let the caller supply names. The listing itself takes names from
//! the file's symbols and generates the rest (see `labels.rs`).

use super::amiga;
use super::references::HunkAddress;

/// Trait for resolving addresses and LVO offsets to symbolic names.
pub trait SymbolResolver {
    /// Resolve a vector offset to a function name.
    ///
    /// `library` is the name that the program opens, without `.library`, such
    /// as `dos` or `timer.device`. The listing only asks when it knows which
    /// base a call goes through.
    fn resolve_lvo(&self, library: &str, offset: i16) -> Option<String>;

    /// Name a location that has no symbol in the file.
    fn resolve_address(&self, address: HunkAddress) -> Option<String>;
}

/// Resolves LVO offsets using the static Amiga OS library tables.
#[derive(Debug, Clone, Copy, Default)]
pub struct LvoResolver;

impl SymbolResolver for LvoResolver {
    fn resolve_lvo(&self, library: &str, offset: i16) -> Option<String> {
        amiga::lookup_lvo(library, offset).map(|s| s.to_string())
    }

    fn resolve_address(&self, _address: HunkAddress) -> Option<String> {
        None
    }
}

/// Chains multiple resolvers, returning the first match.
pub struct CompositeResolver {
    resolvers: Vec<Box<dyn SymbolResolver>>,
}

impl CompositeResolver {
    pub fn new() -> Self {
        CompositeResolver {
            resolvers: Vec::new(),
        }
    }

    pub fn add(&mut self, resolver: Box<dyn SymbolResolver>) {
        self.resolvers.push(resolver);
    }
}

impl Default for CompositeResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl SymbolResolver for CompositeResolver {
    fn resolve_lvo(&self, library: &str, offset: i16) -> Option<String> {
        for r in &self.resolvers {
            if let Some(name) = r.resolve_lvo(library, offset) {
                return Some(name);
            }
        }
        None
    }

    fn resolve_address(&self, address: HunkAddress) -> Option<String> {
        for r in &self.resolvers {
            if let Some(name) = r.resolve_address(address) {
                return Some(name);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lvo_resolver() {
        let resolver = LvoResolver;
        assert_eq!(
            resolver.resolve_lvo("exec", -552),
            Some("_LVOOpenLibrary".to_string())
        );
        assert_eq!(resolver.resolve_lvo("exec", -999), None);
        assert_eq!(resolver.resolve_lvo("unknown", -30), None);
    }

    #[test]
    fn composite_priority() {
        /// Names one location.
        struct Named(HunkAddress, &'static str);

        impl SymbolResolver for Named {
            fn resolve_lvo(&self, _library: &str, _offset: i16) -> Option<String> {
                None
            }

            fn resolve_address(&self, address: HunkAddress) -> Option<String> {
                (address == self.0).then(|| self.1.to_string())
            }
        }

        let at = |hunk, offset| HunkAddress { hunk, offset };
        let mut composite = CompositeResolver::new();
        composite.add(Box::new(Named(at(0, 0x1A), "first")));
        composite.add(Box::new(Named(at(0, 0x1A), "second")));
        composite.add(Box::new(LvoResolver));

        let name = composite.resolve_address(at(0, 0x1A));
        assert_eq!(name.as_deref(), Some("first"));
        assert_eq!(composite.resolve_address(at(1, 0x1A)), None);
        let name = composite.resolve_lvo("exec", -552);
        assert_eq!(name.as_deref(), Some("_LVOOpenLibrary"));
    }
}
