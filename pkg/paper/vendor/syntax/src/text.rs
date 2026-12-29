use std::fmt::Arguments;

pub trait Lines {
    fn add(&mut self, words: Arguments<'_>);

    fn line(&mut self, words: Arguments<'_>) {
        self.add(words);
        self.add(format_args!("\n"));
    }
}

impl Lines for String {
    fn add(&mut self, words: Arguments<'_>) {
        self.push_str(&words.to_string());
    }
}
