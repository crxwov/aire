#include <initguid.h>
#include <portcls.h>
#include <wdmsec.h>
#include <ksmedia.h>
#include "../shared/aire_vmic_ioctl.h"
#include "ring_buffer.h"
#include "miniport_wave.h"
#include "miniport_topo.h"

// {B9B3B8E2-7C4E-42B7-9A1E-42F7E28B1D09}
DEFINE_GUID(
    AIRE_VMIC_CONTROL_CLASS_GUID,
    0xb9b3b8e2, 0x7c4e, 0x42b7, 0x9a, 0x1e, 0x42, 0xf7, 0xe2, 0x8b, 0x1d, 0x09
);

namespace {

static AireRingBuffer g_Ring = {};
static volatile LONG g_ActiveStreams = 0;
static PDEVICE_OBJECT g_ControlDevice = nullptr;
static PDRIVER_DISPATCH g_PcDispatchCreate = nullptr;
static PDRIVER_DISPATCH g_PcDispatchClose = nullptr;
static PDRIVER_DISPATCH g_PcDispatchDeviceControl = nullptr;
static PDRIVER_UNLOAD g_PcDriverUnload = nullptr;

NTSTATUS ControlDispatchCreateClose(PDEVICE_OBJECT DeviceObject, PIRP Irp) {
    if (DeviceObject == g_ControlDevice) {
        Irp->IoStatus.Status = STATUS_SUCCESS;
        Irp->IoStatus.Information = 0;
        IoCompleteRequest(Irp, IO_NO_INCREMENT);
        return STATUS_SUCCESS;
    }
    auto* stack = IoGetCurrentIrpStackLocation(Irp);
    if (stack->MajorFunction == IRP_MJ_CREATE && g_PcDispatchCreate) {
        return g_PcDispatchCreate(DeviceObject, Irp);
    }
    if (stack->MajorFunction == IRP_MJ_CLOSE && g_PcDispatchClose) {
        return g_PcDispatchClose(DeviceObject, Irp);
    }
    return PcDispatchIrp(DeviceObject, Irp);
}

NTSTATUS ControlDispatchDeviceControl(PDEVICE_OBJECT DeviceObject, PIRP Irp) {
    if (DeviceObject != g_ControlDevice) {
        if (g_PcDispatchDeviceControl) {
            return g_PcDispatchDeviceControl(DeviceObject, Irp);
        }
        return PcDispatchIrp(DeviceObject, Irp);
    }

    auto* stack = IoGetCurrentIrpStackLocation(Irp);
    ULONG code = stack->Parameters.DeviceIoControl.IoControlCode;
    ULONG inLen = stack->Parameters.DeviceIoControl.InputBufferLength;
    ULONG outLen = stack->Parameters.DeviceIoControl.OutputBufferLength;
    PVOID buf = Irp->AssociatedIrp.SystemBuffer;

    NTSTATUS status = STATUS_INVALID_DEVICE_REQUEST;
    ULONG_PTR info = 0;

    switch (code) {
    case IOCTL_AIRE_VMIC_WRITE_AUDIO:
        if (!buf || inLen == 0 || (inLen % sizeof(float)) != 0) {
            status = STATUS_INVALID_PARAMETER;
        } else {
            ULONG maxBytes = AIRE_VMIC_MAX_WRITE_SAMPLES * sizeof(float);
            ULONG bytes = (inLen > maxBytes) ? maxBytes : inLen;
            info = g_Ring.Write(static_cast<const UCHAR*>(buf), bytes);
            status = STATUS_SUCCESS;
        }
        break;

    case IOCTL_AIRE_VMIC_GET_STATUS:
        if (!buf || outLen < sizeof(AIRE_VMIC_STATUS)) {
            status = STATUS_BUFFER_TOO_SMALL;
        } else {
            auto* st = static_cast<PAIRE_VMIC_STATUS>(buf);
            st->version = AIRE_VMIC_PROTOCOL_VERSION;
            st->sample_rate = AIRE_VMIC_SAMPLE_RATE;
            st->channels = 1;
            st->ring_fill_bytes = g_Ring.GetFillBytes();
            st->underrun_count = g_Ring.GetUnderruns();
            st->active_streams = static_cast<ULONG>(InterlockedCompareExchange(&g_ActiveStreams, 0, 0));
            info = sizeof(AIRE_VMIC_STATUS);
            status = STATUS_SUCCESS;
        }
        break;

    case IOCTL_AIRE_VMIC_RESET:
        g_Ring.Reset();
        status = STATUS_SUCCESS;
        break;

    default:
        status = STATUS_INVALID_DEVICE_REQUEST;
        break;
    }

    Irp->IoStatus.Status = status;
    Irp->IoStatus.Information = info;
    IoCompleteRequest(Irp, IO_NO_INCREMENT);
    return status;
}

NTSTATUS StartDevice(
    PDEVICE_OBJECT DeviceObject,
    PIRP,
    PRESOURCELIST ResourceList
) {
    PPORT portWave = nullptr;
    PUNKNOWN miniportWave = nullptr;
    PPORT portTopo = nullptr;
    PUNKNOWN miniportTopo = nullptr;
    NTSTATUS status = STATUS_SUCCESS;

    // 1. WaveRT capture subdevice
    status = PcNewPort(&portWave, CLSID_PortWaveRT);
    if (!NT_SUCCESS(status)) goto Cleanup;

    status = CreateAireMiniportWaveRT(&miniportWave, &g_Ring, &g_ActiveStreams);
    if (!NT_SUCCESS(status)) goto Cleanup;

    status = portWave->Init(DeviceObject, nullptr, miniportWave, nullptr, ResourceList);
    if (!NT_SUCCESS(status)) goto Cleanup;

    status = PcRegisterSubdevice(DeviceObject, L"AireWaveCapture", portWave);
    if (!NT_SUCCESS(status)) goto Cleanup;

    // 2. Topology microphone subdevice
    status = PcNewPort(&portTopo, CLSID_PortTopology);
    if (!NT_SUCCESS(status)) goto Cleanup;

    status = CreateAireMiniportTopology(&miniportTopo);
    if (!NT_SUCCESS(status)) goto Cleanup;

    status = portTopo->Init(DeviceObject, nullptr, miniportTopo, nullptr, ResourceList);
    if (!NT_SUCCESS(status)) goto Cleanup;

    status = PcRegisterSubdevice(DeviceObject, L"AireTopoCapture", portTopo);
    if (!NT_SUCCESS(status)) goto Cleanup;

    // 3. Connect Topology Pin 1 (OUT) -> WaveRT Pin 1 (IN)
    status = PcRegisterPhysicalConnection(
        DeviceObject,
        miniportTopo,
        1,
        miniportWave,
        1
    );

Cleanup:
    if (miniportTopo) miniportTopo->Release();
    if (portTopo) portTopo->Release();
    if (miniportWave) miniportWave->Release();
    if (portWave) portWave->Release();
    return status;
}

NTSTATUS AddDevice(PDRIVER_OBJECT DriverObject, PDEVICE_OBJECT PhysicalDeviceObject) {
    return PcAddAdapterDevice(
        DriverObject,
        PhysicalDeviceObject,
        StartDevice,
        2,
        0
    );
}

VOID DriverUnload(PDRIVER_OBJECT DriverObject) {
    UNICODE_STRING dosName = RTL_CONSTANT_STRING(AIRE_VMIC_DOS_DEVICE_NAME);
    IoDeleteSymbolicLink(&dosName);
    if (g_ControlDevice) {
        IoDeleteDevice(g_ControlDevice);
        g_ControlDevice = nullptr;
    }
    g_Ring.Cleanup();
    if (g_PcDriverUnload) {
        g_PcDriverUnload(DriverObject);
    }
}

} // namespace

// Kernel-mode delete operators for NonPagedPool objects.
void __cdecl operator delete(void*) noexcept {}
void __cdecl operator delete(void*, size_t) noexcept {}

extern "C" NTSTATUS DriverEntry(
    PDRIVER_OBJECT DriverObject,
    PUNICODE_STRING RegistryPath
) {
    NTSTATUS status = g_Ring.Init();
    if (!NT_SUCCESS(status)) {
        return status;
    }

    status = PcInitializeAdapterDriver(DriverObject, RegistryPath, AddDevice);
    if (!NT_SUCCESS(status)) {
        g_Ring.Cleanup();
        return status;
    }

    // Create auxiliary control device with explicit SDDL:
    // SYSTEM & Admins = full access, Authenticated Users = read/write audio only.
    UNICODE_STRING ntName = RTL_CONSTANT_STRING(AIRE_VMIC_NT_DEVICE_NAME);
    UNICODE_STRING dosName = RTL_CONSTANT_STRING(AIRE_VMIC_DOS_DEVICE_NAME);
    UNICODE_STRING sddl = RTL_CONSTANT_STRING(L"D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;AU)");

    status = IoCreateDeviceSecure(
        DriverObject,
        0,
        &ntName,
        FILE_DEVICE_SOUND,
        FILE_DEVICE_SECURE_OPEN,
        FALSE,
        &sddl,
        &AIRE_VMIC_CONTROL_CLASS_GUID,
        &g_ControlDevice
    );
    if (!NT_SUCCESS(status)) {
        g_Ring.Cleanup();
        return status;
    }

    status = IoCreateSymbolicLink(&dosName, &ntName);
    if (!NT_SUCCESS(status)) {
        IoDeleteDevice(g_ControlDevice);
        g_ControlDevice = nullptr;
        g_Ring.Cleanup();
        return status;
    }

    g_ControlDevice->Flags |= DO_BUFFERED_IO;
    g_ControlDevice->Flags &= ~DO_DEVICE_INITIALIZING;

    g_PcDispatchCreate = DriverObject->MajorFunction[IRP_MJ_CREATE];
    g_PcDispatchClose = DriverObject->MajorFunction[IRP_MJ_CLOSE];
    g_PcDispatchDeviceControl = DriverObject->MajorFunction[IRP_MJ_DEVICE_CONTROL];
    g_PcDriverUnload = DriverObject->DriverUnload;

    DriverObject->MajorFunction[IRP_MJ_CREATE] = ControlDispatchCreateClose;
    DriverObject->MajorFunction[IRP_MJ_CLOSE] = ControlDispatchCreateClose;
    DriverObject->MajorFunction[IRP_MJ_DEVICE_CONTROL] = ControlDispatchDeviceControl;
    DriverObject->DriverUnload = DriverUnload;

    return STATUS_SUCCESS;
}
