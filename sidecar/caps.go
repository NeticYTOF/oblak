package main

// markAllReadCap is how many channels one mark_all_read walks. It is a named constant
// because diagnostics reports it: the two were the same number written twice, and the
// screen would have gone on saying 25 after someone changed one.
//
// It moved here from runtime.go on 2 Jan 2027. The client's mark_all_read is the one that
// uses it; runtime.go's copy is under the manager build tag and does not compile against
// this package's api.
const markAllReadCap = 25
