# Job-local phase markers; GitLab's own sections cover checkout/cache/artifact time.
nas_phase_name=
nas_phase_start=0
phase_end() {
  nas_phase_now=$(date +%s)
  if [ -n "$nas_phase_name" ]; then
    printf 'NAS_PHASE_END name=%s seconds=%s exit=%s\n' "$nas_phase_name" "$((nas_phase_now - nas_phase_start))" "${1:-0}"
  fi
  nas_phase_name=
}
phase() {
  phase_end 0
  nas_phase_name=$1
  nas_phase_start=$(date +%s)
  printf 'NAS_PHASE_START name=%s epoch=%s\n' "$nas_phase_name" "$nas_phase_start"
}
trap 'phase_end $?' EXIT
