#pragma once

#ifdef _KERNEL_MODE
#include <wdm.h>
#else
#include <windows.h>
#include <winioctl.h>
#include <stdint.h>
#endif

#define AIRE_VMIC_PROTOCOL_VERSION  1U
#define AIRE_VMIC_SAMPLE_RATE       48000U
#define AIRE_VMIC_MAX_WRITE_SAMPLES 4096U

#define AIRE_VMIC_NT_DEVICE_NAME    L"\\Device\\AireVirtualMic"
#define AIRE_VMIC_DOS_DEVICE_NAME   L"\\DosDevices\\AireVirtualMic"
#define AIRE_VMIC_WIN32_PATH        L"\\\\.\\AireVirtualMic"

#define IOCTL_AIRE_VMIC_WRITE_AUDIO \
    CTL_CODE(FILE_DEVICE_SOUND, 0x801, METHOD_BUFFERED, FILE_WRITE_ACCESS)

#define IOCTL_AIRE_VMIC_GET_STATUS \
    CTL_CODE(FILE_DEVICE_SOUND, 0x802, METHOD_BUFFERED, FILE_READ_ACCESS)

#define IOCTL_AIRE_VMIC_RESET \
    CTL_CODE(FILE_DEVICE_SOUND, 0x803, METHOD_BUFFERED, FILE_WRITE_ACCESS)

#pragma pack(push, 4)
typedef struct _AIRE_VMIC_STATUS {
    ULONG version;
    ULONG sample_rate;
    ULONG channels;
    ULONG ring_fill_bytes;
    ULONG underrun_count;
    ULONG active_streams;
} AIRE_VMIC_STATUS, *PAIRE_VMIC_STATUS;
#pragma pack(pop)
