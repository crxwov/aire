#pragma once

#include <wdm.h>

#define AIRE_RING_CAPACITY_BYTES (65536U)
#define AIRE_RING_POOL_TAG       'mriA'

struct AireRingBuffer {
    PUCHAR Buffer;
    ULONG Capacity;
    ULONG ReadPos;
    ULONG WritePos;
    ULONG Count;
    ULONG Underruns;
    KSPIN_LOCK Lock;

    NTSTATUS Init();
    VOID Cleanup();
    VOID Reset();
    ULONG Write(const UCHAR* Data, ULONG Bytes);
    ULONG ReadAtDpc(UCHAR* Dest, ULONG Bytes);
    ULONG GetFillBytes();
    ULONG GetUnderruns();
};
