package main

import "testing"

// The diagnostics caps table is how these numbers get checked instead of taken on
// faith, so every cap the code applies has to be in it, at the value the code uses.
// A cap that is enforced but not reported is invisible; one that is reported at the
// wrong number is worse than invisible.
func TestTheCapsTableMatchesTheConstants(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	out, err := m.diagnostics("T1")
	if err != nil {
		t.Fatalf("diagnostics: %v", err)
	}
	caps, ok := out["caps"].(map[string]interface{})
	if !ok {
		t.Fatalf("caps = %+v", out["caps"])
	}
	want := map[string]interface{}{
		"channels":             maxCachedChannels,
		"messages_per_channel": maxMessagesPerCache,
		"users":                maxCachedUsers,
		"channel_ids":          maxCachedChannelIDs,
		"dm_names":             maxUserNames,
		"page_cache_seconds":   int(pageTTL.Seconds()),
		"upload_bytes":         maxUploadBytes,
		"download_bytes":       maxDownloadBytes,
		"thumb_bytes":          maxThumbBytes,
		"mark_all_read":        markAllReadCap,
	}
	for k, v := range want {
		got, ok := caps[k]
		if !ok {
			t.Errorf("the caps table has no %q; the code applies it", k)
			continue
		}
		if got != v {
			t.Errorf("caps[%q] = %v, want %v", k, got, v)
		}
	}
}
