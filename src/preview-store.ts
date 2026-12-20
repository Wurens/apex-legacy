// Only MP4 blobs explicitly chosen by the user. Nothing here is an install source.
// Each variant gets its own key, even when two videos share a season number.
export async function previewStore(
  slot: string,
  value?: Blob | null,
): Promise<Blob | null> {
  const db = await new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open("apex-legacy-previews", 1);
    request.onupgradeneeded = () => request.result.createObjectStore("movies");
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
  try {
    return await new Promise<Blob | null>((resolve, reject) => {
      const tx = db.transaction(
        "movies",
        value === undefined ? "readonly" : "readwrite",
      );
      const movies = tx.objectStore("movies");
      const request =
        value === undefined
          ? movies.get(slot)
          : value === null
            ? movies.delete(slot)
            : movies.put(value, slot);
      tx.oncomplete = () =>
        resolve(request.result instanceof Blob ? request.result : null);
      tx.onabort = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}
