# storage-bucket

Files take room, and as a network begins every validator keeps all of them. This program lets a bucket somebody
rents keep their contents instead: Cloudflare R2, Amazon S3, or any server at a public address that speaks S3.
The validators still decide what stands at each path and who writes it, and only the contents move.

It suits a network whose people have no computer that is always on with a big disk. Two things come with it that
storage-folder doesn't have: whoever runs the bucket has the files' contents too, and somebody pays the bill.
Say both before you set it up. A NAS or a server in somebody's home isn't reached by this program, so put
storage-folder on that computer.

## Keep the network's files in a bucket

1. **A person makes the bucket**, in the provider's own pages, and a key that may list that one bucket and read,
   write and delete in it. A key for the whole account would hand this network everything else they keep there.
   An expiry rule on the bucket deletes files of the network, so it has none.
2. **Put this program on a computer** that is always on. halo's guide, `## Put a program to work on a computer`,
   says how: its owner sends one `place_within`, with `callers` `"everyone"`, since the whole network calls it. Any
   computer does, a small one too, because what it takes in goes on to the bucket.
3. **The computer's owner fills the form in**: **Add storage** on Storage, `duck://example-0a1b2c3d/blobs`. That
   one press does step 2, tries the bucket and has whoever approves changes here asked to list it, so of step 5
   only `copies` is left. Where the owner approves changes too, the form asks for that with it.

   | field | what goes in |
   |---|---|
   | Address | `https://<account>.r2.cloudflarestorage.com`, or `https://s3.eu-west-1.amazonaws.com` with the bucket's own region |
   | Bucket | its name alone, `harbor-files` |
   | Key ID | the one the provider shows beside the secret key |
   | Secret key | sealed to that computer as they type it, and shown to nobody again |

   Send them the link and what to put where, and never ask for the secret key: a message is read by everyone,
   for good. One that was posted anyway is made anew at the provider. An owner with no app at hand seals the
   value on their own computer with `ducktape seal ducktape-industries/storage-bucket <the computer's key>`,
   which reads it from its input, and `set` takes what it prints as `["secret_key", {"sealed": "<that>"}]`
   beside the three plain ones, `["bucket", {"plain": "harbor-files"}]`.
4. **Read `place`.** `works` says that the computer wrote, read and deleted something there, and `label` is the
   bucket's own mark. `fails` gives the server's words and what they mean, such as the region the bucket is in or
   the right the key lacks.
5. **Have the validators list it, then let go of their copies.** That is blobs' guide, `## Keep large contents off
   the validators' disks`, with the `label` from `place`, the `lane` from `form` and a name people will know it by.

It has worked when blobs' `stowage` shows the storage with everything the network has, and an old file still opens
after the validators let go of theirs. What lies in the bucket has the network's own name in front, so one bucket
serves several networks.

## When it stops

blobs' `storages` says which storage stopped and why. An unpaid bill, a key that was taken back and a bucket
somebody emptied all show there.

- **A new key** goes in as the first one did, and `set` keeps every field you leave out. The address and the bucket may change too, as long as they
  lead to the same contents: a bucket without this one's label is refused, so copy everything first.
- **Try again** after something was put right at the provider: `{"set": {"node": "<key>", "settings": []}}`.
- **The computer it ran on is gone**, and the key with it, but what lay in the bucket still does. Do steps 2 to 4 on
  another computer, with the same address and bucket and a key typed again: `place` finds the label that is there.
  Then the validators `list` it under the name it had, with the new computer's key. Until they do, no file opens
  that lies in the bucket alone.
- **To end it**, bring the contents back first (`copies` 0, or another storage that has them all). Then the
  validators `unlist` it, its owner sends `drop`, and the bucket can be emptied. Emptying it before that loses
  whatever lay there alone.

## Links

`duck://example-0a1b2c3d/blobs` opens Storage, which shows each storage, whether it works, how much it has and how
many must have a file before validators delete it, and `duck://example-0a1b2c3d/blobs/storage/<name>` one of them.

# Inside storage-bucket

`crates/lib/computers/storage-words/README.md` says what every kind of storage speaks: the ops, the form, the label in the
place and the lane its bodies travel on. `crates/lib/computers/storage-kind` is what this kind and storage-folder share.
Here stand the form's fields and, in `halo`, the four requests of S3 (`lib.rs`), what a server's answer means
(`server.rs`) and the signature (`signed.rs`).

A request is signed for the server's own time and region as it last told them, so a computer whose clock is wrong
still works. A body the server finds too large is a refusal of that one object, and any other stops the storage
until a placement tries it again.
