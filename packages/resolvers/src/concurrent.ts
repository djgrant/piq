/**
 * Maps items with a bounded number of calls in progress, returning results in
 * input order. No new calls start after one fails.
 *
 * @throws The first error in input order, among the calls that were made
 */
export async function mapConcurrent<T, R>(
  items: readonly T[],
  concurrency: number,
  map: (item: T) => Promise<R>
): Promise<R[]> {
  const results = new Array<R>(items.length)
  let next = 0
  const failures: Array<{ index: number; error: unknown }> = []

  const work = async () => {
    while (next < items.length && failures.length === 0) {
      const index = next++
      try {
        results[index] = await map(items[index])
      } catch (error) {
        failures.push({ index, error })
      }
    }
  }
  await Promise.all(Array.from({ length: Math.min(concurrency, items.length) }, work))

  if (failures.length > 0) {
    throw failures.reduce((a, b) => (a.index < b.index ? a : b)).error
  }
  return results
}
