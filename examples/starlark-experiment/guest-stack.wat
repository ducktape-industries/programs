(module
 (import "guest" "__stack_pointer" (global $sp (mut i32)))
 (func (export "swap") (param $new i32) (result i32)
   global.get $sp
   local.get $new
   global.set $sp))
