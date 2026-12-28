import { getSummary } from '../api/client'
import type { ServeEvent } from '../api/types'

export interface Snapshot { events: ServeEvent[]; total: number }
export const cap = 10_000

// The server retains the newest entries. A busy journal can roll over without a
// change in count. Compare IDs on every poll and deduplicate page boundaries.
export async function readSnapshot(previous?: Snapshot): Promise<Snapshot> {
  const first = await getSummary(previous ? 50 : 1000)
  const target = Math.min(first.total, cap)
  if (previous && previous.events.length === Math.min(previous.total, cap) && first.total >= previous.total) {
    const overlap = first.events.findIndex(e => e.id === previous.events[0]?.id)
    if (overlap === 0 && previous.total === first.total) return previous
    if (overlap > 0 && first.total <= previous.total + overlap) {
      return { total: first.total, events: [...first.events.slice(0, overlap), ...previous.events].slice(0, target) }
    }
  }
  const entries = new Map(first.events.map(e => [e.id, e]))
  let offset = first.events.length
  while (offset < target && offset > 0) {
    const page = await getSummary(Math.min(1000, target - offset), offset)
    if (!page.events.length) break
    for (const event of page.events) entries.set(event.id, event)
    offset += page.events.length
  }
  return { events: Array.from(entries.values()), total: first.total }
}
