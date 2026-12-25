  
# Agent Guide: Driving the UI
  
## Timing rules  
  
- Between keys: `wait:50`.  
- `key:<name>:<ms>`: hold 20–5000 ms (default 120); step duration = hold + 120 ms.  
- After `ram-cycle`: boot 1–2 s; verify with `shot`.  
- Bluetooth startup: 6–7 s; keys ignored during "Turning on...".  
- Bluetooth search: 10–11 s.  
- `tools/e281 ram-cycle shot`: 60–120 s; foreground, standalone.  
- Avoid long fixed waits; verify with screenshots.  
- Prefer calls under 20 s with one-line status; user messages may interrupt calls.  
  
## Tool  
  
```sh  
tools/e281 run key:ok wait:50 key:down wait:50 shot  
```  
  
- Keys: `up down left right ok soft_l soft_r call end star pound ext_a ext_b 0..9`.  
- Steps: `wait:<ms>` (0–600000), `shot`, `regs:usb`, `rtc:<n>`, `btlast`.  
- Screenshots: `build/debug/<run id>/<step index>.png` (zero-based).  
- Run directory printed last; newest PNG: `ls <dir> | tail -2` (`results.json` last).  
- Take/read one screenshot per walk.  
- `tools/e281 info`: build ID, uptime.
- Stale response/timeout: wait, retry; if hung, power cycle without CALL (`docs/RAM_BOOT.md`).  
  
## Known state  
  
- Reboot → Home.  
- Start walks with `key:end` (dismiss toast / return toward Home).  
- Keypad auto-lock: 1 min inactivity (Settings > Display).  
- Unlock: `key:soft_l wait:100 key:star wait:200`.  
- Verify screen after inactivity.
## Menu map  
  
- Home: `soft_l` Menu, `soft_r` Contacts.  
- App grid: initial selection 3D Demo; Settings directly left.  
- Settings (`os/shell/src/menus.rs`):  
1. Profiles  
2. Display  
3. Appearance  
4. Sound  
5. Connections (Bluetooth, USB storage)  
6. Date & time (Set the clock, Alarm)  
7. Language & input  
8. System (Import contacts, Tests, Reset settings)  
9. About phone  
- `soft_r` / `end`: back one level; `end` on Home harmless.

## State-change checklist  

- [ ] Keypad unlocked.
- [ ] Screen and selected row verified.