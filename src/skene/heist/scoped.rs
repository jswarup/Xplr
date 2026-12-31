// scoped.rs ---------------------------------------------------------------------------------------
use crate::silo::{ Buff, MutArr, USeg };
use crate::stalks::work::SpinMutex;

// Disjoint borrowed work partitions whose worker threads join before returning.

//-------------------------------------------------------------------------------------------------
/// Owns a worker's unclaimed suffix and its offset in the original writable range.
struct ScopedChunks< 'a, T>
{
    _Start:     u32,
    _Rest:      MutArr< 'a, T>,
}

impl< 'a, T> ScopedChunks< 'a, T>
{
    // Move one disjoint prefix out of the queue, leaving the suffix for the next claim.
    fn  Take( &mut self, size: u32) -> Option< ( u32, MutArr< 'a, T>)>
    {
        if self._Rest.IsEmpty()
        {
            return None;
        }
        let     start           = self._Start;
        let     ( chunk, tail)  = std::mem::take( &mut self._Rest).SplitAt( size);
        self._Start += chunk.Len();
        self._Rest = tail;
        return Some( ( start, chunk));
    }
}

//-------------------------------------------------------------------------------------------------

/// Bounded partitions of borrowed work. Threads join before return.
/// Only ForEachStealingMut shares unclaimed chunks between workers.
#[derive(Copy, Clone, Debug)]
pub struct ScopedExecutor
{
    _Workers: u32,
}

impl ScopedExecutor
{
    // Construct ScopedExecutor
    pub fn New(workers: u32) -> Self
    {
        Self { _Workers: workers.max(1) }
    }

    pub fn WorkerCount(&self, total: u32) -> u32
    {
        self._Workers.min(total)
    }

    /// Keep short ranges serial. Budget up to two chunks per worker once the
    /// input can fill at least two minimum chunks. Empty ranges still need a positive step.
    pub fn  ChooseChunkSize( &self, len: u32, minChunk: u32) -> u32
    {
        if self._Workers == 1
        {
            return len.max( 1);
        }
        let     chunks  = ( len / minChunk.max( 1)).clamp( 1, self._Workers.saturating_mul( 2));
        return len.div_ceil( chunks).max( 1);
    }

    /// Balanced nonempty partitions, with extra elements assigned to earlier workers.
    pub fn Partition(&self, total: u32, worker: u32) -> USeg
    {
        let count = self.WorkerCount(total);
        if worker >= count {
            return USeg::Empty();
        }
        let base = total / count;
        let remainder = total % count;
        let start = worker * base + worker.min(remainder);
        let len = base + u32::from(worker < remainder);
        USeg::WithLen(start, len)
    }

    // Run the action on each assigned index range
    pub fn ForEachRange<F>(&self, total: u32, action: F)
        where F: Fn(u32, u32, u32) + Sync
    {
        let count = self.WorkerCount(total);
        if count == 0 {
            return;
        }
        if count == 1 {
            action(0, 0, total);
            return;
        }
        std::thread::scope(|scope| {
            let action = &action;
            USeg::FromLen(count - 1).Traverse(|worker| {
                let partition = self.Partition(total, worker);
                scope.spawn(move || action(worker, partition.First(),
                                           partition.First() + partition.Size()));
            });
            let partition = self.Partition(total, count - 1);
            action(count - 1, partition.First(), total);
        });
    }

    /// Move disjoint mutable views to callbacks with their global starting offsets.
    pub fn ForEachMut<'a, T, F>(&self, values: MutArr<'a, T>, action: F)
        where T: Send,
              F: Fn(u32, u32, MutArr<'a, T>) + Sync
    {
        let count = self.WorkerCount(values.Len());
        if count != 0 {
            Self::RunMut(values, 0, 0, count, &action);
        }
    }

    /// Split each worker's range into chunks. Idle workers can claim remaining chunks
    /// from peers. Each callback owns its view and receives its original starting index.
    pub fn  ForEachStealingMut< 'a, T, F>( &self, values: MutArr< 'a, T>, chunkSize: u32, action: F)
    where
        T: Send,
        F: Fn( u32, u32, MutArr< 'a, T>) + Sync,
    {
        assert!( chunkSize != 0, "Chunk size must be positive");
        let     chunks      = values.Len().div_ceil( chunkSize);
        let     count       = self.WorkerCount( chunks);
        let     mut source  = ScopedChunks { _Start: 0, _Rest: values };
        if count <= 1
        {
            while let Some( ( start, chunk)) = source.Take( chunkSize)
            {
                action( 0, start, chunk);
            }
            return;
        }

        let     queues  = Buff::FromDispenser( count, |worker| {
            let     size            = self.Partition( chunks, worker).Size().saturating_mul( chunkSize);
            let     ( start, rest)  = source.Take( size).unwrap();
            SpinMutex::New( ScopedChunks { _Start: start, _Rest: rest })
        });
        self.ForEachRange( count, |worker, _, _| {
            // No new chunks are published during the scan. One pass drains every queue.
            let     mut victim  = worker;
            queues.USeg().Traverse( |_| {
                loop
                {
                    let     next    = queues[victim].Lock().Take( chunkSize);
                    let     Some( ( start, chunk)) = next else { break; };
                    action( worker, start, chunk);
                }
                victim = if victim + 1 == count { 0 } else { victim + 1 };
            });
        });
    }

    // Run mutable
    fn RunMut<'a, T, F>(values: MutArr<'a, T>, worker: u32, start: u32, count: u32, action: &F)
        where T: Send,
              F: Fn(u32, u32, MutArr<'a, T>) + Sync
    {
        if count == 1 {
            action(worker, start, values);
            return;
        }
        let leftCount = count / 2;
        let leftLen = (values.Len() / count) * leftCount
            + (values.Len() % count).min(leftCount);
        let (left, right) = values.SplitAt(leftLen);
        std::thread::scope(|scope| {
            scope.spawn(move || Self::RunMut(left, worker, start, leftCount, action));
            Self::RunMut(right, worker + leftCount, start + leftLen, count - leftCount, action);
        });
    }
}

//-------------------------------------------------------------------------------------------------
