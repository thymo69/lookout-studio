# Ableton Live 12 training run, 2026-12-17 05:52

**1/2 passed**


Runs on a fresh empty set (Session view, 2 MIDI + 2 audio tracks, 2 returns). Nothing here saves, exports or deletes. Checks compare UI Automation state before and after each step.

## FAIL  play: "start playback"  (11144 ms)
- app_action "start playback" -> Lookout Studio overlay is not running (stale control file)
- check: Play = 'off', want 'on'

## PASS  stop: "stop"  (11165 ms)
- app_action "stop" -> Lookout Studio overlay is not running (stale control file)
- check: Play = 'off', want 'off'
