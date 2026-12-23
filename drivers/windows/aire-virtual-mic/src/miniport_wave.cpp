#include "miniport_wave.h"
#include "../shared/aire_vmic_ioctl.h"

namespace {

static KSDATARANGE_AUDIO g_CaptureRanges[] = {
    {
        {
            sizeof(KSDATARANGE_AUDIO),
            0,
            0,
            0,
            STATICGUIDOF(KSDATAFORMAT_TYPE_AUDIO),
            STATICGUIDOF(KSDATAFORMAT_SUBTYPE_IEEE_FLOAT),
            STATICGUIDOF(KSDATAFORMAT_SPECIFIER_WAVEFORMATEX)
        },
        2,      // Max channels
        32,     // Min bits
        32,     // Max bits
        48000,  // Min sample rate
        48000   // Max sample rate
    },
    {
        {
            sizeof(KSDATARANGE_AUDIO),
            0,
            0,
            0,
            STATICGUIDOF(KSDATAFORMAT_TYPE_AUDIO),
            STATICGUIDOF(KSDATAFORMAT_SUBTYPE_PCM),
            STATICGUIDOF(KSDATAFORMAT_SPECIFIER_WAVEFORMATEX)
        },
        2,      // Max channels
        16,     // Min bits
        16,     // Max bits
        48000,  // Min sample rate
        48000   // Max sample rate
    }
};

static PKSDATARANGE g_CaptureRangePtrs[] = {
    reinterpret_cast<PKSDATARANGE>(&g_CaptureRanges[0]),
    reinterpret_cast<PKSDATARANGE>(&g_CaptureRanges[1])
};

static KSDATARANGE g_BridgeRange = {
    sizeof(KSDATARANGE),
    0,
    0,
    0,
    STATICGUIDOF(KSDATAFORMAT_TYPE_AUDIO),
    STATICGUIDOF(KSDATAFORMAT_SUBTYPE_ANALOG),
    STATICGUIDOF(KSDATAFORMAT_SPECIFIER_NONE)
};

static PKSDATARANGE g_BridgeRangePtrs[] = {
    &g_BridgeRange
};

static PCPIN_DESCRIPTOR g_WavePins[] = {
    // Pin 0: Capture Host pin
    {
        1, 1, 0,
        nullptr,
        {
            0, nullptr, 0, nullptr,
            SIZEOF_ARRAY(g_CaptureRangePtrs), g_CaptureRangePtrs,
            KSPIN_DATAFLOW_OUT,
            KSPIN_COMMUNICATION_SINK,
            &KSCATEGORY_AUDIO,
            nullptr,
            0
        }
    },
    // Pin 1: Capture Bridge pin (connects to topology microphone pin)
    {
        0, 0, 0,
        nullptr,
        {
            0, nullptr, 0, nullptr,
            SIZEOF_ARRAY(g_BridgeRangePtrs), g_BridgeRangePtrs,
            KSPIN_DATAFLOW_IN,
            KSPIN_COMMUNICATION_NONE,
            &KSCATEGORY_AUDIO,
            nullptr,
            0
        }
    }
};

static PCCONNECTION_DESCRIPTOR g_WaveConnections[] = {
    { PCFILTER_NODE, 1, PCFILTER_NODE, 0 }
};

static PCFILTER_DESCRIPTOR g_WaveFilterDescriptor = {
    0,
    nullptr,
    sizeof(PCPIN_DESCRIPTOR),
    SIZEOF_ARRAY(g_WavePins),
    g_WavePins,
    sizeof(PCNODE_DESCRIPTOR),
    0,
    nullptr,
    SIZEOF_ARRAY(g_WaveConnections),
    g_WaveConnections,
    0,
    nullptr
};

static BOOLEAN ParseWaveFormat(PKSDATAFORMAT DataFormat, AireWaveFormat* OutFmt) {
    if (!DataFormat || !OutFmt) {
        return FALSE;
    }
    if (DataFormat->FormatSize < sizeof(KSDATAFORMAT_WAVEFORMATEX)) {
        return FALSE;
    }
    auto* wf = reinterpret_cast<PKSDATAFORMAT_WAVEFORMATEX>(DataFormat);
    const WAVEFORMATEX& wfx = wf->WaveFormatEx;
    if (wfx.nSamplesPerSec != AIRE_VMIC_SAMPLE_RATE) {
        return FALSE;
    }
    if (wfx.nChannels < 1 || wfx.nChannels > 2) {
        return FALSE;
    }
    if (wfx.wFormatTag == WAVE_FORMAT_IEEE_FLOAT && wfx.wBitsPerSample == 32) {
        OutFmt->IsFloat = TRUE;
    } else if (wfx.wFormatTag == WAVE_FORMAT_PCM && wfx.wBitsPerSample == 16) {
        OutFmt->IsFloat = FALSE;
    } else if (wfx.wFormatTag == WAVE_FORMAT_EXTENSIBLE &&
               DataFormat->FormatSize >= sizeof(KSDATAFORMAT) + sizeof(WAVEFORMATEXTENSIBLE)) {
        auto* ext = reinterpret_cast<const WAVEFORMATEXTENSIBLE*>(&wf->WaveFormatEx);
        if (IsEqualGUIDAligned(ext->SubFormat, KSDATAFORMAT_SUBTYPE_IEEE_FLOAT) &&
            wfx.wBitsPerSample == 32) {
            OutFmt->IsFloat = TRUE;
        } else if (IsEqualGUIDAligned(ext->SubFormat, KSDATAFORMAT_SUBTYPE_PCM) &&
                   wfx.wBitsPerSample == 16) {
            OutFmt->IsFloat = FALSE;
        } else {
            return FALSE;
        }
    } else {
        return FALSE;
    }

    OutFmt->SampleRate = wfx.nSamplesPerSec;
    OutFmt->Channels = wfx.nChannels;
    OutFmt->BitsPerSample = wfx.wBitsPerSample;
    return TRUE;
}

static VOID StreamDpcRoutine(PKDPC, PVOID DeferredContext, PVOID, PVOID) {
    auto* stream = static_cast<AireMiniportWaveRTStream*>(DeferredContext);
    if (stream) {
        stream->OnTimerTick();
    }
}

} // namespace

// ---------------------------------------------------------------------------
// AireMiniportWaveRTStream
// ---------------------------------------------------------------------------

AireMiniportWaveRTStream::AireMiniportWaveRTStream(
    PPORTWAVERTSTREAM PortStream,
    AireRingBuffer* Ring,
    volatile LONG* ActiveStreams,
    const AireWaveFormat& Fmt
)
    : m_RefCount(1),
      m_PortStream(PortStream),
      m_Ring(Ring),
      m_ActiveStreams(ActiveStreams),
      m_Format(Fmt),
      m_State(KSSTATE_STOP),
      m_Mdl(nullptr),
      m_Buffer(nullptr),
      m_BufferSize(0),
      m_WriteOffset(0),
      m_TotalWrittenBytes(0),
      m_TimerActive(FALSE),
      m_FracFrames(0.0) {
    if (m_PortStream) {
        m_PortStream->AddRef();
    }
    m_LastQpc = KeQueryPerformanceCounter(&m_QpcFreq);
    KeInitializeSpinLock(&m_PosLock);
    KeInitializeTimerEx(&m_Timer, NotificationTimer);
    KeInitializeDpc(&m_Dpc, StreamDpcRoutine, this);
    RtlZeroMemory(m_ScratchMono, sizeof(m_ScratchMono));
    InterlockedIncrement(m_ActiveStreams);
}

AireMiniportWaveRTStream::~AireMiniportWaveRTStream() {
    SetState(KSSTATE_STOP);
    InterlockedDecrement(m_ActiveStreams);
    if (m_PortStream) {
        m_PortStream->Release();
        m_PortStream = nullptr;
    }
}

STDMETHODIMP_(ULONG) AireMiniportWaveRTStream::AddRef() {
    return static_cast<ULONG>(InterlockedIncrement(&m_RefCount));
}

STDMETHODIMP_(ULONG) AireMiniportWaveRTStream::Release() {
    LONG ref = InterlockedDecrement(&m_RefCount);
    if (ref == 0) {
        this->~AireMiniportWaveRTStream();
        ExFreePoolWithTag(this, AIRE_WAVE_POOL_TAG);
    }
    return static_cast<ULONG>(ref);
}

STDMETHODIMP AireMiniportWaveRTStream::QueryInterface(REFIID InterfaceId, PVOID* Object) {
    if (!Object) {
        return STATUS_INVALID_PARAMETER;
    }
    *Object = nullptr;
    if (IsEqualGUIDAligned(InterfaceId, IID_IUnknown) ||
        IsEqualGUIDAligned(InterfaceId, IID_IMiniportWaveRTStream)) {
        *Object = static_cast<PMINIPORTWAVERTSTREAM>(this);
        AddRef();
        return STATUS_SUCCESS;
    }
    return STATUS_NOINTERFACE;
}

STDMETHODIMP AireMiniportWaveRTStream::AllocateAudioBuffer(
    ULONG RequestedSize,
    PMDL* AudioBufferMdl,
    ULONG* ActualSize,
    ULONG* OffsetFromFirstPage,
    MEMORY_CACHING_TYPE* CacheType
) {
    if (!AudioBufferMdl || !ActualSize || !OffsetFromFirstPage || !CacheType) {
        return STATUS_INVALID_PARAMETER;
    }
    if (RequestedSize == 0) {
        return STATUS_INVALID_PARAMETER;
    }

    PHYSICAL_ADDRESS low;
    low.QuadPart = 0;
    PHYSICAL_ADDRESS high;
    high.QuadPart = -1LL;
    PMDL mdl = m_PortStream->AllocatePagesForMdl(high, RequestedSize);
    if (!mdl) {
        mdl = m_PortStream->AllocateContiguousPagesForMdl(low, high, RequestedSize);
    }
    if (!mdl) {
        return STATUS_INSUFFICIENT_RESOURCES;
    }

    PVOID mapped = m_PortStream->MapAllocatedPages(mdl, MmCached);
    if (!mapped) {
        m_PortStream->FreePagesFromMdl(mdl);
        return STATUS_INSUFFICIENT_RESOURCES;
    }

    ULONG actual = MmGetMdlByteCount(mdl);
    RtlZeroMemory(mapped, actual);

    m_Mdl = mdl;
    m_Buffer = static_cast<PUCHAR>(mapped);
    m_BufferSize = actual;
    m_WriteOffset = 0;
    m_TotalWrittenBytes = 0;

    *AudioBufferMdl = mdl;
    *ActualSize = actual;
    *OffsetFromFirstPage = 0;
    *CacheType = MmCached;
    return STATUS_SUCCESS;
}

STDMETHODIMP_(VOID) AireMiniportWaveRTStream::FreeAudioBuffer(PMDL AudioBufferMdl, ULONG) {
    SetState(KSSTATE_STOP);
    if (m_Buffer && m_Mdl) {
        m_PortStream->UnmapAllocatedPages(m_Buffer, m_Mdl);
        m_Buffer = nullptr;
    }
    if (AudioBufferMdl) {
        m_PortStream->FreePagesFromMdl(AudioBufferMdl);
    }
    m_Mdl = nullptr;
    m_BufferSize = 0;
}

STDMETHODIMP_(VOID) AireMiniportWaveRTStream::GetHWLatency(KSRTAUDIO_HWLATENCY* hwLatency) {
    if (!hwLatency) {
        return;
    }
    hwLatency->FifoSize = 480 * (m_Format.BitsPerSample / 8) * m_Format.Channels;
    hwLatency->ChipsetDelay = 0;
    hwLatency->CodecDelay = 0;
}

STDMETHODIMP AireMiniportWaveRTStream::GetPositionRegister(KSRTAUDIO_HWREGISTER*) {
    return STATUS_NOT_SUPPORTED;
}

STDMETHODIMP AireMiniportWaveRTStream::GetClockRegister(KSRTAUDIO_HWREGISTER*) {
    return STATUS_NOT_SUPPORTED;
}

STDMETHODIMP AireMiniportWaveRTStream::SetFormat(PKSDATAFORMAT DataFormat) {
    AireWaveFormat fmt = {};
    if (!ParseWaveFormat(DataFormat, &fmt)) {
        return STATUS_INVALID_PARAMETER;
    }
    m_Format = fmt;
    return STATUS_SUCCESS;
}

STDMETHODIMP AireMiniportWaveRTStream::SetState(KSSTATE State) {
    m_State = State;
    if (State == KSSTATE_RUN) {
        if (!m_TimerActive) {
            m_LastQpc = KeQueryPerformanceCounter(&m_QpcFreq);
            m_FracFrames = 0.0;
            LARGE_INTEGER due;
            due.QuadPart = -100000LL; // 10 ms
            KeSetTimerEx(&m_Timer, due, 10, &m_Dpc);
            m_TimerActive = TRUE;
        }
    } else if (m_TimerActive) {
        KeCancelTimer(&m_Timer);
        KeFlushQueuedDpcs();
        m_TimerActive = FALSE;
    }
    return STATUS_SUCCESS;
}

STDMETHODIMP AireMiniportWaveRTStream::GetPosition(PKSAUDIO_POSITION Position) {
    if (!Position) {
        return STATUS_INVALID_PARAMETER;
    }
    KIRQL oldIrql;
    KeAcquireSpinLock(&m_PosLock, &oldIrql);
    Position->WriteOffset = m_WriteOffset;
    Position->PlayOffset = m_WriteOffset;
    KeReleaseSpinLock(&m_PosLock, oldIrql);
    return STATUS_SUCCESS;
}

VOID AireMiniportWaveRTStream::OnTimerTick() {
    if (m_State != KSSTATE_RUN || !m_Buffer || m_BufferSize == 0) {
        return;
    }

    // Track real wall-clock elapsed frames via QPC to avoid timer-jitter drift.
    LARGE_INTEGER now = KeQueryPerformanceCounter(nullptr);
    ULONG frames = 480;
    if (m_QpcFreq.QuadPart > 0 && now.QuadPart > m_LastQpc.QuadPart) {
        double elapsedSec =
            static_cast<double>(now.QuadPart - m_LastQpc.QuadPart) /
            static_cast<double>(m_QpcFreq.QuadPart);
        m_LastQpc = now;
        double exactFrames = elapsedSec * static_cast<double>(m_Format.SampleRate) + m_FracFrames;
        if (exactFrames > 1024.0) {
            exactFrames = 1024.0;
            m_FracFrames = 0.0;
        } else if (exactFrames < 0.0) {
            exactFrames = 0.0;
            m_FracFrames = 0.0;
        }
        frames = static_cast<ULONG>(exactFrames);
        m_FracFrames = exactFrames - static_cast<double>(frames);
    } else {
        m_LastQpc = now;
    }
    if (frames == 0) {
        return;
    }
    const ULONG monoBytes = frames * sizeof(float);
    m_Ring->ReadAtDpc(reinterpret_cast<PUCHAR>(m_ScratchMono), monoBytes);

    const ULONG frameBytes = (m_Format.BitsPerSample / 8) * m_Format.Channels;
    KeAcquireSpinLockAtDpcLevel(&m_PosLock);

    for (ULONG i = 0; i < frames; ++i) {
        float s = m_ScratchMono[i];
        if (s > 1.0f) s = 1.0f;
        if (s < -1.0f) s = -1.0f;

        if (m_WriteOffset + frameBytes > m_BufferSize) {
            m_WriteOffset = 0;
        }
        PUCHAR dst = m_Buffer + m_WriteOffset;

        if (m_Format.IsFloat) {
            auto* outF = reinterpret_cast<float*>(dst);
            for (USHORT ch = 0; ch < m_Format.Channels; ++ch) {
                outF[ch] = s;
            }
        } else {
            SHORT pcm = static_cast<SHORT>(s * 32767.0f);
            auto* outI = reinterpret_cast<SHORT*>(dst);
            for (USHORT ch = 0; ch < m_Format.Channels; ++ch) {
                outI[ch] = pcm;
            }
        }

        m_WriteOffset = (m_WriteOffset + frameBytes) % m_BufferSize;
        m_TotalWrittenBytes += frameBytes;
    }

    KeReleaseSpinLockFromDpcLevel(&m_PosLock);
}

// ---------------------------------------------------------------------------
// AireMiniportWaveRT
// ---------------------------------------------------------------------------

AireMiniportWaveRT::AireMiniportWaveRT(AireRingBuffer* Ring, volatile LONG* ActiveStreams)
    : m_RefCount(1),
      m_Port(nullptr),
      m_Ring(Ring),
      m_ActiveStreams(ActiveStreams) {}

AireMiniportWaveRT::~AireMiniportWaveRT() {
    if (m_Port) {
        m_Port->Release();
        m_Port = nullptr;
    }
}

STDMETHODIMP_(ULONG) AireMiniportWaveRT::AddRef() {
    return static_cast<ULONG>(InterlockedIncrement(&m_RefCount));
}

STDMETHODIMP_(ULONG) AireMiniportWaveRT::Release() {
    LONG ref = InterlockedDecrement(&m_RefCount);
    if (ref == 0) {
        this->~AireMiniportWaveRT();
        ExFreePoolWithTag(this, AIRE_WAVE_POOL_TAG);
    }
    return static_cast<ULONG>(ref);
}

STDMETHODIMP AireMiniportWaveRT::QueryInterface(REFIID InterfaceId, PVOID* Object) {
    if (!Object) {
        return STATUS_INVALID_PARAMETER;
    }
    *Object = nullptr;
    if (IsEqualGUIDAligned(InterfaceId, IID_IUnknown) ||
        IsEqualGUIDAligned(InterfaceId, IID_IMiniport) ||
        IsEqualGUIDAligned(InterfaceId, IID_IMiniportWaveRT)) {
        *Object = static_cast<PMINIPORTWAVERT>(this);
        AddRef();
        return STATUS_SUCCESS;
    }
    return STATUS_NOINTERFACE;
}

STDMETHODIMP AireMiniportWaveRT::GetDescription(PPCFILTER_DESCRIPTOR* OutFilterDescriptor) {
    if (!OutFilterDescriptor) {
        return STATUS_INVALID_PARAMETER;
    }
    *OutFilterDescriptor = &g_WaveFilterDescriptor;
    return STATUS_SUCCESS;
}

STDMETHODIMP AireMiniportWaveRT::DataRangeIntersection(
    ULONG,
    PKSDATARANGE,
    PKSDATARANGE,
    ULONG,
    PVOID,
    PULONG
) {
    return STATUS_NOT_IMPLEMENTED;
}

STDMETHODIMP AireMiniportWaveRT::Init(
    PUNKNOWN,
    PRESOURCELIST,
    PPORTWAVERT Port
) {
    if (!Port) {
        return STATUS_INVALID_PARAMETER;
    }
    m_Port = Port;
    m_Port->AddRef();
    return STATUS_SUCCESS;
}

STDMETHODIMP AireMiniportWaveRT::NewStream(
    PMINIPORTWAVERTSTREAM* OutStream,
    PPORTWAVERTSTREAM PortStream,
    ULONG,
    BOOLEAN Capture,
    PKSDATAFORMAT DataFormat
) {
    if (!OutStream || !PortStream || !Capture) {
        return STATUS_INVALID_PARAMETER;
    }
    AireWaveFormat fmt = {};
    if (!ParseWaveFormat(DataFormat, &fmt)) {
        return STATUS_INVALID_PARAMETER;
    }

    PVOID mem = ExAllocatePool2(POOL_FLAG_NON_PAGED, sizeof(AireMiniportWaveRTStream), AIRE_WAVE_POOL_TAG);
    if (!mem) {
        return STATUS_INSUFFICIENT_RESOURCES;
    }
    auto* stream = new (mem) AireMiniportWaveRTStream(PortStream, m_Ring, m_ActiveStreams, fmt);
    *OutStream = stream;
    return STATUS_SUCCESS;
}

STDMETHODIMP AireMiniportWaveRT::GetDeviceDescription(PDEVICE_DESCRIPTION OutDescription) {
    if (!OutDescription) {
        return STATUS_INVALID_PARAMETER;
    }
    RtlZeroMemory(OutDescription, sizeof(DEVICE_DESCRIPTION));
    OutDescription->Version = DEVICE_DESCRIPTION_VERSION;
    OutDescription->Master = TRUE;
    OutDescription->ScatterGather = TRUE;
    OutDescription->Dma32BitAddresses = TRUE;
    OutDescription->Dma64BitAddresses = TRUE;
    OutDescription->InterfaceType = Internal;
    OutDescription->MaximumLength = 65536;
    return STATUS_SUCCESS;
}

NTSTATUS CreateAireMiniportWaveRT(
    PUNKNOWN* Unknown,
    AireRingBuffer* Ring,
    volatile LONG* ActiveStreams
) {
    if (!Unknown || !Ring || !ActiveStreams) {
        return STATUS_INVALID_PARAMETER;
    }
    PVOID mem = ExAllocatePool2(POOL_FLAG_NON_PAGED, sizeof(AireMiniportWaveRT), AIRE_WAVE_POOL_TAG);
    if (!mem) {
        return STATUS_INSUFFICIENT_RESOURCES;
    }
    auto* miniport = new (mem) AireMiniportWaveRT(Ring, ActiveStreams);
    *Unknown = static_cast<PUNKNOWN>(miniport);
    return STATUS_SUCCESS;
}
