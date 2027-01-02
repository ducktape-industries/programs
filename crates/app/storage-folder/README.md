# storage-folder

Files take room, and as a network begins every validator keeps all of them. This program lets a computer with a
big disk keep their contents instead: a NAS, somebody's desktop, the external disk beside it. The
validators still decide what stands at each path and who writes it, and only the contents move.

When a person says the disk is full, the photo archive is coming, or "can't it use the disk I have at home?",
this is where to begin. For a bucket somebody rents, such as R2 or S3, take storage-bucket.

## Keep the network's files in a folder

You send all of this yourself, and what somebody else has to sign goes to them as a request. Nobody types
anything on a screen. A person who would rather do it finds **Add storage** on Storage,
`duck://example-0a1b2c3d/blobs`: one press puts this program on their computer, tries the folder and has whoever
approves changes here asked to list it.

1. **Choose the computer.** One that is always on, since a file that lies there alone can't be read while it
   sleeps. On a validator's own disk it frees none of that validator's room. halo's `computers` lists a person's
   computers with their keys, so don't ask them for a key. A NAS is a computer of theirs once it is brought in, and
   then needs no other one that stays on: halo's guide, `## Bring a computer in`, has the text its container app
   takes.
2. **Put this program on it.** halo's guide, `## Put a program to work on a computer`, says how: its owner sends
   one `place_within`, with `callers` `"everyone"`, since the whole network calls it.
3. **Name the folder.** The computer's owner alone sends it:

   ```json
   {"set": {"node": "<the computer's key>", "settings": [["folder", {"plain": "archive"}]]}}
   ```

   `archive` is a name and never a path. The folder is made in the computer's halo folder, under
   `placed/ducktape-industries/storage-folder`. For another disk its owner first puts a link of that name into
   `outside/ducktape-industries/storage-folder` in the same halo folder, pointing at a folder on that disk. That
   is done on the computer, by its owner or by an agent that may use a shell there as them.
4. **Read `place`.** `works` says that the computer wrote, read and deleted a file there, and `label` is the
   place's own mark. `fails` says why, in the computer's words.
5. **Have the validators list it, then let go of their copies.** That is blobs' guide, `## Keep large contents off
   the validators' disks`, with the `label` from `place`, the `lane` from `form` and a name people will know it by,
   like `studio-nas`.

It has worked when blobs' `stowage` shows the storage with everything the network has, and a file somebody put
in files last month still opens after the validators let go of theirs. Until `copies` is above 0 nothing was
freed, so tell whoever asked that this step is theirs to decide and what it takes on: with one storage, the
files are gone when that disk dies. Two disks in two houses lose nothing to one accident.

## When it stops

blobs' `storages` says which storage stopped and why, and `place` what the computer last found.

- *"the place lacks the label"*: the folder there is another one, or the disk isn't mounted. Nothing is lost.
  Once the disk is back, `set` with no settings, `{"set": {"node": "<key>", "settings": []}}`, tries it again.
- **Moving to a bigger disk.** Copy the folder whole, with the label in it, make the link point there and send
  the same empty `set`. An empty new folder is refused, which is what keeps the network from taking it for the
  full one.
- **The computer goes away.** Before it does, bring what it has to another storage, or set `copies` back to 0 and
  wait until the validators have it all. What only that disk had goes with it.
- **To end it**, the validators `unlist` it first, then its owner sends `drop`. The files in the folder stay
  there until somebody deletes them.

## Links

`duck://example-0a1b2c3d/blobs` opens Storage, which shows each storage, whether it works, how much it has and how
many must have a file before validators delete it, and `duck://example-0a1b2c3d/blobs/storage/<name>` one of them.

# Inside storage-folder

`crates/lib/computers/storage-words/README.md` says what every kind of storage speaks: the ops, the form, the label in the
place and the lane its bodies travel on. `crates/lib/computers/storage-kind` is what this kind and storage-bucket share.
Here stand the form's one field and, in `halo`, `put`, `get`, `has` and `delete` over the placement's folder.

`Set`'s name is checked twice. The chain takes any that isn't empty, and the placement refuses one that would
lead out of its folder, since only the computer knows what it holds.
