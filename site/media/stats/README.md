# Homepage statistics screenshots

Captured 2026-12-11 from Keyala renderers at dev `3b261e3`. All values, app names and usage are synthetic. No personal account, provider key, prompt, real usage or provider charge is shown. Screens are English; homepage explanations and image alternatives are localized.

- `personal-usage-trend-demo-en.png`: iPhone 16 Pro Simulator, actual `KeyUsageView`, 30-day Money view with provider groups.
- `personal-usage-detail-demo-en.png`: the same native view, switched to Usage and table display, scrolled to a selected day's reported input/output tokens.
- `developer-report-demo-en.jpg`: actual web console `reportView` and styles, rendered offline with the fictional Paperplane app; daily requests, models, countries and local-time heatmap.

The personal capture uses a separate unsigned simulator bundle, replacing only the usage data source and app entry/lifecycle with offline fixtures. The shipped view, chart and table implementations are retained. The console capture replaces boot with direct report rendering and disables API transport. Screenshot pixels are not retouched. Original images are linked from the homepage for full-size inspection.

The two captures use separate fictional datasets: personal account usage and a builder's app report. Costs represent demo Keyala records, not invoices or savings claims. Only calls through Keyala are represented.

Regenerate from the same renderers and explicit demo datasets, confirm Money/Usage and chart/table state, inspect the selected day, capture without credentials, then verify the homepage at desktop and mobile widths. Keep demo labels visible in the page's captions. The isolated capture harness, demo JSON and review evidence remain in the ignored local coordination area.

The personal screenshots retain the app’s normal scrolled viewport, including partial content at its edges. The top total in the detail screenshot is the whole 30-day period; only date-labeled provider rows describe the selected day. Individual PNGs contain no added demo watermark; their homepage badges, captions and this provenance file supply that context.
