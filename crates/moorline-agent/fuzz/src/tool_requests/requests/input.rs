/// Longest string taken from the input.
const MAX_TEXT: u8 = 48;

/// The input, read byte by byte; past its end every byte is 0.
pub(super) struct Input<'a>(pub(super) &'a [u8]);

impl Input<'_> {
    pub(super) fn byte(&mut self) -> Option<u8> {
        let (&byte, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(byte)
    }

    pub(super) fn any(&mut self) -> u8 {
        self.byte().unwrap_or(0)
    }

    pub(super) fn text(&mut self) -> String {
        let len = usize::from(self.any() % MAX_TEXT).min(self.0.len());
        let (text, rest) = self.0.split_at(len);
        self.0 = rest;
        String::from_utf8_lossy(text).into_owned()
    }
}

/// The item at `index`, wrapping around.
pub(super) fn nth<T>(items: &[T], index: u8) -> &T {
    &items[usize::from(index) % items.len()]
}
