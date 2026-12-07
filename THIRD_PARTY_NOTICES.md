# Third-Party Notices

`agy-route` embeds or adapts the following open-source components:

## 1. agy-powertools (MIT License)
- **Source**: https://github.com/WhiteBr1ck/agy-powertools
- **Files**: `assets/native_ui/*` (embedded into `agy-route.exe` via `src/core/powertools_bundle.rs`)
- **License**: MIT License — full license text is included in `assets/native_ui/LICENSE` and distributed alongside release binaries.

## 2. Dashboard Calendar Vendor Bundle (MIT License)
- **Files**: Bundled inside `assets/native_ui/calendar-vendor.js` (adapted from `agy-powertools` dashboard calendar widget)
- **Included Projects**:
  - `react-day-picker` — https://github.com/gpbl/react-day-picker (Copyright (c) Giampaolo Bellavite, MIT License)
  - `date-fns` — https://github.com/date-fns/date-fns (Copyright (c) Sasha Koss and Lesha Koss, MIT License)
  - `@date-fns/tz` — https://github.com/date-fns/tz (Copyright (c) Sasha Koss, MIT License)
  - `HextaUI` (`DateRangeCalendar`) — https://github.com/preetsuthar17/HextaUI (Copyright (c) Preet Suthar, MIT License)
