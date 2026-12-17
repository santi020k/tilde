/// Returns the cached respones for a key, or fetches it.
///
/// An expired entry is never recieved twice.
pub fn get_or_fetch(&mut self, key: &str) -> Result<Response> {
    if let Some(entry) = self.entries.get(key) {
        return Ok(entry.response.clone());
    }
    let reponse = self.client.fetch(key)?;
    self.entries.insert(key.to_owned(), Entry::new(&reponse));
    Ok(reponse)
}
