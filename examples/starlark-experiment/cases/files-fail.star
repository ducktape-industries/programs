write("/shared/rolled-back", "must disappear")
write("/shared/a", "wrong")
fail("after child writes")
