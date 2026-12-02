"""Project native proposals into bounded bands, evidence and fixed safe notes."""

from .errors import ApiError, ProcessingError
from .high_frequency import summary
from .project_settings import settings_projection


def suggestion(value, analysis):
    if not isinstance(value, dict) or not isinstance(analysis, dict):
        raise ProcessingError("Missing EQ suggestion")
    try:
        bands = settings_projection({"manual_eq": value.get("bands")})["manual_eq"]
        evidence = summary(value.get("high_frequency"), analysis.get("sample_rate"), analysis.get("duration_s"))
        no_change = value.get("no_change", False)
        limit = value.get("combined_limit_db")
        active = [band for band in bands if band["on"]]
        if type(no_change) is not bool or (
            no_change and any(band["gain"] != 0 or band["type"].endswith("_cut") for band in active)
        ):
            raise ValueError("Invalid no-change decision")
        if limit is not None and (
            type(limit) not in (int, float) or limit != 1.5
            or sum(abs(band["gain"]) for band in active) > limit
            or any(band["type"].endswith("_cut") or band["gain"] > 0
                   or band["gain"] != 0 and (band["type"] not in ("bell", "high_shelf")
                   or band["type"] == "high_shelf" and band["q"] > 0.707) for band in active)
        ):
            raise ValueError("Invalid Gentler limit")
    except (ValueError, TypeError, OverflowError, ApiError) as error:
        raise ProcessingError("Invalid EQ suggestion") from error
    notes = ["No change recommended. Weak evidence for EQ; your current EQ was kept." if no_change else
             "Review the measured proposal by listening before applying; a profile is not a quality score."]
    if limit is not None:
        notes.append("Gentler limits the complete suggested curve to 1.5 dB.")
    if evidence is None:
        notes.append("High-frequency evidence is unavailable; no excess-high-frequency claim is made.")
    elif evidence["excess_candidate"]:
        notes.append(f"Repeated or sustained broadband energy is concentrated at {evidence['band_low_hz'] / 1000:g}–{evidence['band_high_hz'] / 1000:g} kHz in {evidence['candidate_fraction'] * 100:.0f}% of sampled active windows. This is a review candidate, not proof of audible harshness, damage or instrument identity.")
        if bands[6]["on"] and bands[6]["gain"] < 0:
            notes.append("The Air shelf affects all audio in that region and cannot restore missing instrument detail.")
    else:
        notes.append("No repeated excess-high-frequency candidate met the detector's evidence requirements.")
    if evidence is not None and evidence["sampling_capped"]:
        notes.append("Analysis sampled bounded windows; candidate seconds describe observed windows, not continuous coverage.")
    return {"bands": bands, "notes": notes, "high_frequency": evidence,
            "no_change": no_change, "combined_limit_db": limit}
