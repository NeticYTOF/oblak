//go:build windows

package main

import (
	"syscall"
	"unsafe"
)

// The sidecar's own working set, for the diagnostics screen. ui-spec 10.16 asks for the current
// RSS of both processes; this is the sidecar's half, and only the OS knows it - runtime.MemStats
// counts what the Go heap holds, not what the process has resident, and a screen that answered
// with the heap would be answering a different question.
//
// psapi's GetProcessMemoryInfo takes a HANDLE and a struct the caller sizes, so the struct is
// declared here with its two leading counters and the working-set field at the offset Windows
// puts it. The pseudo handle from GetCurrentProcess is the process itself, which is the one
// number this package can honestly report.
type processMemoryCounters struct {
	CB                         uint32
	PageFaultCount             uint32
	PeakWorkingSetSize         uintptr
	WorkingSetSize             uintptr
	QuotaPeakPagedPoolUsage    uintptr
	QuotaPagedPoolUsage        uintptr
	QuotaPeakNonPagedPoolUsage uintptr
	QuotaNonPagedPoolUsage     uintptr
	PagefileUsage              uintptr
	PeakPagefileUsage          uintptr
}

var (
	psapi                = syscall.NewLazyDLL("psapi.dll")
	getProcessMemoryInfo = psapi.NewProc("GetProcessMemoryInfo")
)

// rssKB is the process's resident set in kilobytes, and whether the OS answered. A failed call
// reports nothing rather than zero: a screen that says 0 KB is a screen making a claim.
func rssKB() (uint64, bool) {
	proc, err := syscall.GetCurrentProcess()
	if err != nil {
		return 0, false
	}
	pmc := processMemoryCounters{CB: uint32(unsafe.Sizeof(processMemoryCounters{}))}
	ok, _, _ := getProcessMemoryInfo.Call(
		uintptr(proc),
		uintptr(unsafe.Pointer(&pmc)),
		uintptr(pmc.CB),
	)
	if ok == 0 {
		return 0, false
	}
	return uint64(pmc.WorkingSetSize) / 1024, true
}
