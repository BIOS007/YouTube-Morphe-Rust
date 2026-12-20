(module
  ;; YTForge WASM Plugin ABI v1 (capability-gated imports)
  (import "ytforge" "log" (func $log (param i32 i32)))
  (import "ytforge" "toast" (func $toast (param i32 i32)))
  (import "ytforge" "storage_inc" (func $storage_inc (param i32 i32) (result i32)))

  (memory (export "memory") 1)
  (data (i32.const 0) "wasm-video-counter ready")
  (data (i32.const 32) "wasm_video_count")
  (data (i32.const 64) "WASM plugin counted video")

  (func (export "on_init") (result i32)
    (call $log (i32.const 0) (i32.const 24))
    (i32.const 0)
  )

  ;; Returns persisted incremented count stored in SQLite via capability: storage
  (func (export "on_video_lookup") (param $likes i32) (param $dislikes i32) (param $sb_count i32) (result i32)
    (local $count i32)
    (local.set $count (call $storage_inc (i32.const 32) (i32.const 16)))
    (call $toast (i32.const 64) (i32.const 25))
    (local.get $count)
  )
)
