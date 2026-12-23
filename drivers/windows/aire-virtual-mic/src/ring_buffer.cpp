#include "ring_buffer.h"

NTSTATUS AireRingBuffer::Init() {
    KeInitializeSpinLock(&Lock);
    Capacity = AIRE_RING_CAPACITY_BYTES;
    ReadPos = 0;
    WritePos = 0;
    Count = 0;
    Underruns = 0;
    Buffer = static_cast<PUCHAR>(
        ExAllocatePool2(POOL_FLAG_NON_PAGED, Capacity, AIRE_RING_POOL_TAG)
    );
    if (!Buffer) {
        return STATUS_INSUFFICIENT_RESOURCES;
    }
    RtlZeroMemory(Buffer, Capacity);
    return STATUS_SUCCESS;
}

VOID AireRingBuffer::Cleanup() {
    if (Buffer) {
        ExFreePoolWithTag(Buffer, AIRE_RING_POOL_TAG);
        Buffer = nullptr;
    }
    Count = 0;
    ReadPos = 0;
    WritePos = 0;
}

VOID AireRingBuffer::Reset() {
    KIRQL oldIrql;
    KeAcquireSpinLock(&Lock, &oldIrql);
    ReadPos = 0;
    WritePos = 0;
    Count = 0;
    Underruns = 0;
    KeReleaseSpinLock(&Lock, oldIrql);
}

ULONG AireRingBuffer::Write(const UCHAR* Data, ULONG Bytes) {
    if (!Buffer || !Data || Bytes == 0) {
        return 0;
    }

    KIRQL oldIrql;
    KeAcquireSpinLock(&Lock, &oldIrql);

    // If incoming chunk is larger than ring capacity, keep the newest tail.
    if (Bytes >= Capacity) {
        Data += (Bytes - Capacity);
        Bytes = Capacity;
        ReadPos = 0;
        WritePos = 0;
        Count = 0;
    }

    // Overwrite oldest unread bytes on overflow to stay low-latency.
    if (Count + Bytes > Capacity) {
        ULONG drop = (Count + Bytes) - Capacity;
        ReadPos = (ReadPos + drop) % Capacity;
        Count -= drop;
    }

    ULONG first = min(Bytes, Capacity - WritePos);
    RtlCopyMemory(Buffer + WritePos, Data, first);
    if (Bytes > first) {
        RtlCopyMemory(Buffer, Data + first, Bytes - first);
    }
    WritePos = (WritePos + Bytes) % Capacity;
    Count += Bytes;

    KeReleaseSpinLock(&Lock, oldIrql);
    return Bytes;
}

ULONG AireRingBuffer::ReadAtDpc(UCHAR* Dest, ULONG Bytes) {
    if (!Dest || Bytes == 0) {
        return 0;
    }
    if (!Buffer) {
        RtlZeroMemory(Dest, Bytes);
        return 0;
    }

    KeAcquireSpinLockAtDpcLevel(&Lock);

    ULONG toRead = min(Bytes, Count);
    if (toRead > 0) {
        ULONG first = min(toRead, Capacity - ReadPos);
        RtlCopyMemory(Dest, Buffer + ReadPos, first);
        if (toRead > first) {
            RtlCopyMemory(Dest + first, Buffer, toRead - first);
        }
        ReadPos = (ReadPos + toRead) % Capacity;
        Count -= toRead;
    }

    if (toRead < Bytes) {
        RtlZeroMemory(Dest + toRead, Bytes - toRead);
        Underruns++;
    }

    KeReleaseSpinLockFromDpcLevel(&Lock);
    return toRead;
}

ULONG AireRingBuffer::GetFillBytes() {
    KIRQL oldIrql;
    KeAcquireSpinLock(&Lock, &oldIrql);
    ULONG fill = Count;
    KeReleaseSpinLock(&Lock, oldIrql);
    return fill;
}

ULONG AireRingBuffer::GetUnderruns() {
    KIRQL oldIrql;
    KeAcquireSpinLock(&Lock, &oldIrql);
    ULONG u = Underruns;
    KeReleaseSpinLock(&Lock, oldIrql);
    return u;
}
