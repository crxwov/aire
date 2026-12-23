#pragma once

#include <portcls.h>
#include <ksmedia.h>
#include "ring_buffer.h"

#ifndef AIRE_PLACEMENT_NEW_DEFINED
#define AIRE_PLACEMENT_NEW_DEFINED
inline void* __cdecl operator new(size_t, void* p) noexcept { return p; }
inline void __cdecl operator delete(void*, void*) noexcept {}
#endif

#define AIRE_WAVE_POOL_TAG 'wriA'

struct AireWaveFormat {
    ULONG SampleRate;
    USHORT Channels;
    USHORT BitsPerSample;
    BOOLEAN IsFloat;
};

class AireMiniportWaveRTStream : public IMiniportWaveRTStream {
public:
    AireMiniportWaveRTStream(
        PPORTWAVERTSTREAM PortStream,
        AireRingBuffer* Ring,
        volatile LONG* ActiveStreams,
        const AireWaveFormat& Fmt
    );
    virtual ~AireMiniportWaveRTStream();

    // IUnknown
    STDMETHODIMP_(ULONG) AddRef() override;
    STDMETHODIMP_(ULONG) Release() override;
    STDMETHODIMP QueryInterface(REFIID InterfaceId, PVOID* Object) override;

    // IMiniportWaveRTStream
    STDMETHODIMP AllocateAudioBuffer(
        ULONG RequestedSize,
        PMDL* AudioBufferMdl,
        ULONG* ActualSize,
        ULONG* OffsetFromFirstPage,
        MEMORY_CACHING_TYPE* CacheType
    ) override;

    STDMETHODIMP_(VOID) FreeAudioBuffer(PMDL AudioBufferMdl, ULONG BufferSize) override;
    STDMETHODIMP_(VOID) GetHWLatency(KSRTAUDIO_HWLATENCY* hwLatency) override;
    STDMETHODIMP GetPositionRegister(KSRTAUDIO_HWREGISTER* Register) override;
    STDMETHODIMP GetClockRegister(KSRTAUDIO_HWREGISTER* Register) override;
    STDMETHODIMP SetFormat(PKSDATAFORMAT DataFormat) override;
    STDMETHODIMP SetState(KSSTATE State) override;
    STDMETHODIMP GetPosition(PKSAUDIO_POSITION Position) override;

    VOID OnTimerTick();

private:
    LONG m_RefCount;
    PPORTWAVERTSTREAM m_PortStream;
    AireRingBuffer* m_Ring;
    volatile LONG* m_ActiveStreams;
    AireWaveFormat m_Format;
    KSSTATE m_State;

    PMDL m_Mdl;
    PUCHAR m_Buffer;
    ULONG m_BufferSize;
    ULONG m_WriteOffset;
    ULONGLONG m_TotalWrittenBytes;

    KTIMER m_Timer;
    KDPC m_Dpc;
    BOOLEAN m_TimerActive;
    KSPIN_LOCK m_PosLock;

    LARGE_INTEGER m_QpcFreq;
    LARGE_INTEGER m_LastQpc;
    double m_FracFrames;

    float m_ScratchMono[1024];
};

class AireMiniportWaveRT : public IMiniportWaveRT {
public:
    explicit AireMiniportWaveRT(AireRingBuffer* Ring, volatile LONG* ActiveStreams);
    virtual ~AireMiniportWaveRT();

    // IUnknown
    STDMETHODIMP_(ULONG) AddRef() override;
    STDMETHODIMP_(ULONG) Release() override;
    STDMETHODIMP QueryInterface(REFIID InterfaceId, PVOID* Object) override;

    // IMiniport
    STDMETHODIMP GetDescription(PPCFILTER_DESCRIPTOR* OutFilterDescriptor) override;
    STDMETHODIMP DataRangeIntersection(
        ULONG PinId,
        PKSDATARANGE DataRange,
        PKSDATARANGE MatchingDataRange,
        ULONG OutputBufferLength,
        PVOID ResultantFormat,
        PULONG ResultantFormatLength
    ) override;

    // IMiniportWaveRT
    STDMETHODIMP Init(
        PUNKNOWN UnknownAdapter,
        PRESOURCELIST ResourceList,
        PPORTWAVERT Port
    ) override;

    STDMETHODIMP NewStream(
        PMINIPORTWAVERTSTREAM* OutStream,
        PPORTWAVERTSTREAM PortStream,
        ULONG Pin,
        BOOLEAN Capture,
        PKSDATAFORMAT DataFormat
    ) override;

    STDMETHODIMP GetDeviceDescription(PDEVICE_DESCRIPTION OutDescription) override;

private:
    LONG m_RefCount;
    PPORTWAVERT m_Port;
    AireRingBuffer* m_Ring;
    volatile LONG* m_ActiveStreams;
};

NTSTATUS CreateAireMiniportWaveRT(
    PUNKNOWN* Unknown,
    AireRingBuffer* Ring,
    volatile LONG* ActiveStreams
);
