// Tells the host page something about a save without letting it touch the
// save: the file may already be emptied, so what the host does with the news
// (throw, reject, never answer) is not waited for, and its failure leaves a
// debug line only.

const ignored = (error: unknown) => console.debug('The page around the editor failed when told of a save:', error);

export function tellHost(tell: () => unknown): void {
  try {
    void Promise.resolve(tell()).catch(ignored);
  } catch (error) {
    ignored(error);
  }
}
