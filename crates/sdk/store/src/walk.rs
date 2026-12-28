//! A cursored listing read whole, page after page, by whoever asks for its pages.
use program::Error;
use program::code::STALE;

/// One page of a cursored listing: its rows and the cursor of the page after.
pub type Rows<T> = (Vec<T>, Option<Vec<u8>>);

pub async fn all_pages<T, F: Future<Output = Result<Rows<T>, Error>>>(
    mut ask: impl FnMut(Option<Vec<u8>>) -> F,
) -> Result<Vec<T>, Error> {
    let (mut rows, mut after) = (Vec::new(), None);
    loop {
        let has_a_cursor = after.is_some();
        match ask(after).await {
            Err(refusal) => {
                let was_rewritten = has_a_cursor && refusal.code == STALE;
                if !was_rewritten {
                    return Err(refusal);
                }
                (rows, after) = (Vec::new(), None);
            }
            Ok((more, next)) => {
                rows.extend(more);
                if next.is_none() {
                    return Ok(rows);
                }
                after = next;
            }
        }
    }
}
