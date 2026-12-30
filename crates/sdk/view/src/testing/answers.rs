use borsh::BorshSerialize;

use super::{FakeHost, StreamSender, TestNotifier};
use crate::Answers;
use crate::answers::Answering;
use crate::host::Error;
use crate::methods::{AnswerDevice, DeviceAsked, WatchDeviceAsks};

/// One [`Answers`] and its [`FakeHost`], driven as the app drives it.
pub struct TestAnswers<A: Answers> {
    part: TestNotifier<Answering<A>>,
    asks: StreamSender<WatchDeviceAsks>,
    last: u64,
}

impl<A: Answers> Default for TestAnswers<A> {
    fn default() -> Self {
        let part = TestNotifier::new();
        let asks = part.host().stream::<WatchDeviceAsks>();
        Self {
            part,
            asks,
            last: 0,
        }
    }
}

impl<A: Answers> TestAnswers<A> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn host(&self) -> FakeHost {
        self.part.host()
    }

    pub fn start(&mut self) {
        self.part.start();
    }

    pub fn stop(&mut self) {
        self.part.stop();
    }

    pub fn ask(&mut self, from: &str, body: &impl BorshSerialize) -> u64 {
        self.last += 1;
        self.asks.send(DeviceAsked::Open {
            ask: self.last,
            from: from.to_owned(),
            body: borsh::to_vec(body).expect("an ask encodes"),
        });
        self.run_until_parked();
        self.last
    }

    pub fn let_go(&mut self, ask: u64) {
        self.asks.send(DeviceAsked::Closed { ask });
        self.run_until_parked();
    }

    pub fn answer(&self, ask: u64) -> Option<Result<Vec<u8>, Error>> {
        let answers = self.host().requests::<AnswerDevice>().into_iter();
        let mut its_own = answers.filter(|answer| answer.ask == ask);
        let answer = its_own.next()?.answer;
        assert!(its_own.next().is_none(), "one ask is answered once");
        Some(answer)
    }

    pub fn run_until_parked(&mut self) {
        self.part.run_until_parked();
    }
}
