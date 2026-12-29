use std::fmt::Debug;

use crate::store::StoreKey;

use crate::query::error::QueryError;

pub trait Reads {
    fn read_input(&mut self, key: &StoreKey) -> Result<Option<Vec<u8>>, QueryError>;
    fn input_digest(&mut self, key: &StoreKey) -> Result<Option<StoreKey>, QueryError>;
    fn exists(&mut self, key: &StoreKey) -> Result<bool, QueryError>;
    fn read_stage<St>(&mut self, stage: &St, input: &St::Input) -> Result<St::Output, QueryError>
    where
        St: Stage + Clone + 'static,
        St::Input: 'static,
        St::Output: 'static;
}

pub trait Stage {
    const NAME: &'static str;
    const VERSION: u64;

    type Input: Clone + Debug;
    type Output: Clone + Debug;

    fn key(&self, input: &Self::Input) -> StoreKey;
    fn encode_output(output: &Self::Output) -> Vec<u8>;
    fn decode_output(bytes: &[u8]) -> Result<Self::Output, QueryError>;
    fn run<R: Reads>(&self, reads: &mut R, input: &Self::Input) -> Result<Self::Output, QueryError>;
}
