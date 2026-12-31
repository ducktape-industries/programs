#!/usr/bin/perl
# Speaks the Agent Client Protocol (https://agentclientprotocol.com) for Aside, which speaks none.
#
# Each prompt runs Aside's own command, `aside exec` or `aside session resume`, and what that writes as
# it goes is passed on: from its output the words, from its errors the headings and steps. Beside
# those two it runs `aside session stop` and `aside session inspect`, and nothing else. It gives Aside no
# more leave than Aside has by itself: what Aside has to ask, it asks on the screen of its own computer.
#
# A talk has a name here before Aside has one for it, so ~/.aside-acp holds a file for each talk, with
# Aside's name of it.
use strict;
use warnings;
use Encode ();
use Errno qw(EINTR);
use IO::Select;
use IPC::Open3;
use JSON::PP;
use Symbol;

my $ASIDE = $ENV{ASIDE_CLI} || "$ENV{HOME}/.local/bin/aside";
my $TALKS = "$ENV{HOME}/.aside-acp";
my $JSON  = JSON::PP->new->utf8->canonical;

# It likes to answer with a page of HTML, which nothing but its own window draws.
my $READ_IN_A_CHAT = "What you answer is read as Markdown in a chat, outside Aside: write no visual block.";

my %KINDS = (read_file => "read", repl => "execute", webfetch => "fetch", websearch => "search");
# What a step is called with that says best what it does, the first of these it has.
my @TELLING = qw(title search_queries url path objective query);

my $STRING = qr/'(?:[^'\\]++|\\.)*+'|"(?:[^"\\]++|\\.)*+"|`(?:[^`\\]++|\\.)*+`/s;
my $CALL   = qr/\A([A-Za-z_][\w.-]*)(\((?:$STRING|[^'"`()]++|(?2))*+\))( \[call_[\w.-]+(?:\|[\w.-]+)*\])?\z/;
my @SOURCE = ("<citation", "</citation");

$ENV{CI} = $ENV{NO_COLOR} = 1;
$ENV{ASIDE_CLI_UPDATE_CHECK} = 0;
my $process = new_name();
my $steps = 0;
my ($turn, $gone);
my $asked = "";

unless (caller) {
    pipe my $lost, my $here or die "pipe: $!";
    $SIG{$_} = sub { close $here unless $gone; $gone = 1 } for qw(HUP INT TERM PIPE);
    1 while listen_to(\*STDIN, $lost);
}

# With no client left, drain the command until it gives us the name to stop it by.
sub listen_to {
    my ($client, $lost) = @_;
    if ($gone) {
        $client = undef;
        cancel() if $turn;
    }
    return 0 unless $turn || $client;
    my @open = $turn ? grep { $turn->{$_} } qw(err out) : ();
    my $watch = IO::Select->new(map { $turn->{$_} } @open);
    $watch->add($client, $lost) if $client;
    my %ready = map { fileno $_ => 1 } $watch->can_read;
    if (!$gone && $client && $ready{fileno $client}) {
        my $read = sysread $client, $asked, 1 << 20, length $asked;
        return 1 if !defined $read && $! == EINTR;
        $gone = 1 if !$read;
        while (!$gone && $asked =~ s/^([^\n]*)\n//) {
            heard($1);
        }
    }
    cancel() if $client && $gone && $turn;
    for my $from (@open) {
        next if !$ready{fileno $turn->{$from}};
        my $read = sysread $turn->{$from}, my $written, 1 << 20;
        next if !defined $read && $! == EINTR;
        if ($read) {
            $from eq "out" ? words($written) : works($written);
        } else {
            delete $turn->{$from};
        }
    }
    ended() if $turn && !$turn->{out} && !$turn->{err};
    return 1;
}

sub heard {
    my $said = eval { $JSON->decode($_[0]) };
    return if ref $said ne "HASH" || !defined $said->{method};
    my ($method, $id) = @$said{qw(method id)};
    if (!defined $id) {
        my $talk = ($said->{params} || {})->{sessionId} // "";
        cancel() if $method eq "session/cancel" && $turn && $talk eq $turn->{talk};
        return;
    }
    my %answers = (
        "initialize"     => \&initialize,
        "session/new"    => \&begin,
        "session/load"   => \&go_on,
        "session/prompt" => \&prompt,
    );
    my $answer = $answers{$method} || sub { refuse(-32601, "There is no $method here.") };
    my $result = eval { $answer->($said->{params} || {}, $id) };
    if (my $why = $@) {
        write_line(id => $id, error => ref $why ? $why : { code => -32603, message => $why });
    } elsif ($result) {
        write_line(id => $id, result => $result);
    }
}

sub initialize {
    return {
        protocolVersion   => 1,
        agentInfo         => { name => "aside-acp", title => "Aside", version => "1" },
        agentCapabilities => { loadSession => JSON::PP::true },
        authMethods       => [],
    };
}

sub begin { return { sessionId => new_name() } }

sub new_name {
    open my $random, "<:raw", "/dev/urandom" or die "/dev/urandom: $!";
    read($random, my $bytes, 16) == 16 or die "/dev/urandom: $!";
    return unpack "H*", $bytes;
}

sub go_on {
    my ($about) = @_;
    refuse(-32600, "It is at another prompt.") if $turn;
    my $session = session_of($about->{sessionId});
    my $now     = $session ? inspected($session) : { refused => "Session not found" };
    if (my $why = $now->{refused}) {
        refuse($why =~ /session not found/i ? -32002 : -32603, $why);
    }
    if ($now->{status} eq "running") {
        refuse(-32603, "Aside could not stop the previous turn.") unless stopped($session);
    }
    return {};
}

# `ended` answers it, once Aside is done.
sub prompt {
    my ($about, $id) = @_;
    refuse(-32600, "It is at another prompt.") if $turn;
    my $talk    = $about->{sessionId};
    my $session = session_of($talk);
    my $words   = join "\n\n", map { said_in($_) } @{ $about->{prompt} };
    $words = "$READ_IN_A_CHAT\n\n$words" if !$session;
    $words =~ tr/\0//d;
    my @how = $session ? ("session", "resume", $session) : ("exec");
    $turn = {
        started(@how, "--", Encode::encode("UTF-8", $words)),
        id      => $id,
        talk    => $talk,
        session => $session,
        begun   => 0,
        line    => "",
        results => 0,
        steps   => [],
        bytes   => { out => "", err => "" },
        citation => "",
    };
    return;
}

sub said_in {
    my ($block) = @_;
    return $block->{text} // $block->{uri} // ($block->{resource} || {})->{text} // "";
}

sub works {
    $turn->{line} .= letters("err", $_[0]);
    while ($turn->{line} =~ s/\A([^\n]*)\n//) {
        line($1);
    }
}

# Aside prints an indented call over several lines. The result following it can itself contain
# examples of calls. Inside a result only take a call with Aside's own trailing id.
sub line {
    my ($line) = @_;
    if (!$turn->{begun}) {
        if ($line =~ /\A(?:created new|continuing existing) session: (\S+)\z/) {
            $turn->{session} = $1;
            $turn->{begun} = 1;
            eval { keep() } or $turn->{lost} = $@;
            cancel() if $turn->{is_to_stop} || $gone || $turn->{lost};
        } elsif ($line =~ /^Error: (.*)/) {
            $turn->{refused} = $1;
        }
        return;
    }
    my $partial = delete $turn->{call};
    if ($line =~ /^Thinking: (\*\*.+\*\*)$/) {
        my $heading = $1;
        finish_steps("completed");
        $turn->{in_result} = 0;
        update("agent_thought_chunk", content => said("$heading\n\n"));
    } elsif ($line =~ /^ > /) {
        $turn->{in_result} = 1;
        if (@{ $turn->{steps} }) {
            finish_steps("completed") if ++$turn->{results} == @{ $turn->{steps} };
        }
    } elsif ($turn->{blank} && $line =~ /^[A-Za-z_][\w.-]*\(/) {
        $turn->{call} = $line;
    } elsif ($partial && $line =~ /^     /) {
        $turn->{call} = "$partial\n$line";
    } elsif (!$turn->{in_result} && $line =~ /^Error: (.*)/) {
        $turn->{refused} = $1;
    }
    $turn->{blank} = !length $line;
    return unless $turn->{call} && $line =~ /[)\]]$/;
    return unless $turn->{call} =~ $CALL;
    my ($name, $with, $id) = ($1, $2, $3);
    delete $turn->{call};
    return if $turn->{in_result} && !$id;
    $turn->{in_result} = 0;
    step($name, $with);
}

# Without the tags Aside marks its sources with, which its own window alone reads.
sub words {
    my $text = $turn->{citation} . letters("out", $_[0]);
    $text =~ s/<\/?citation\b[^<>]*>//g;
    my $end = $text =~ /(<[^<>]*)\z/ ? $1 : "";
    my $is_begun = $end && grep { !index($_, $end) || !index($end, $_) } @SOURCE;
    $turn->{citation} = $is_begun ? $end : "";
    $text = substr $text, 0, length($text) - length $turn->{citation};
    update("agent_message_chunk", content => said($text)) if length $text;
}

sub said { return { type => "text", text => $_[0] } }

# What Aside wrote, but for a letter that came in part and waits for its rest.
sub letters {
    my ($from, $written) = @_;
    $turn->{bytes}{$from} .= $written;
    return Encode::decode("UTF-8", $turn->{bytes}{$from}, Encode::STOP_AT_PARTIAL);
}

sub step {
    my ($name, $with) = @_;
    my $id = "$process-" . ++$steps;
    push @{ $turn->{steps} }, $id;
    my $does  = does($with);
    my $kind  = $KINDS{$name};
    my $title = !length $does ? $name : $kind ? $does : "$name: $does";
    update("tool_call", toolCallId => $id, kind => $kind || "other", title => $title, status => "in_progress");
}

sub does {
    my ($with) = @_;
    my ($key, %said) = "";
    while ($with =~ /\G(?:(\w+): |($STRING)|.)/gs) {
        $key = $1 if defined $1;
        push @{ $said{$key} }, unquoted($2) if defined $2;
    }
    my ($telling) = grep { $said{$_} } @TELLING;
    return $telling ? join(", ", @{ $said{$telling} }) : "";
}

sub unquoted {
    my $text = substr $_[0], 1, -1;
    my %stands_for = (n => "\n", r => "\r", t => "\t");
    $text =~ s/\\(?:u([0-9A-Fa-f]{4})|x([0-9A-Fa-f]{2})|(.))/
        defined $3 ? $stands_for{$3} || $3 : chr hex($1 || $2)/gsex;
    return $text;
}

# Results in one batch can come out of order and don't name the calls they belong to.
sub finish_steps {
    my ($status) = @_;
    for my $id (@{ $turn->{steps} }) {
        update("tool_call_update", toolCallId => $id, status => $status);
    }
    $turn->{steps} = [];
    $turn->{results} = 0;
}

sub ended {
    my $has_failed = exited_with($turn->{pid});
    line($turn->{line}) if length $turn->{line};
    finish_steps($has_failed ? "failed" : "completed");
    update("agent_message_chunk", content => said($turn->{citation})) if length $turn->{citation};
    if ($gone) {
        undef $turn;
        return;
    }
    my $now = $turn->{session} ? inspected($turn->{session}) : {};
    update("usage_update", used => $now->{used}, size => $now->{size}) if $now->{size};
    my $over = $turn;
    undef $turn;
    if (my $lost = $over->{lost}) {
        return write_line(id => $over->{id}, error => { code => -32603, message => $lost });
    }
    my $result = { stopReason => $over->{stopped} ? "cancelled" : "end_turn" };
    return write_line(id => $over->{id}, result => $result) if !$has_failed || $over->{stopped};

    my $is_stopped = ($now->{status} || "") eq "interrupted";
    my $why = $over->{refused} || $now->{failed} || $now->{refused};
    $why ||= $is_stopped ? "It was stopped in Aside itself." : "Aside ended without a word of why.";
    write_line(id => $over->{id}, error => { code => -32603, message => $why });
}

sub cancel {
    $turn->{is_to_stop} = 1;
    return if !$turn->{begun} || exists $turn->{stopped};
    $turn->{stopped} = eval { stopped($turn->{session}) };
    $turn->{lost} = "Aside could not stop this turn." unless $turn->{stopped};
}

sub stopped {
    my ($said, undef, $exit) = run("session", "stop", $_[0]);
    return !$exit && $said =~ /^Stopped/;
}

sub inspected {
    my ($said, $errors) = run("session", "inspect", "--json", $_[0]);
    my $about   = eval { $JSON->decode($said) } || {};
    my $why     = ref $about->{error} ? $about->{error}{message} : $about->{error};
    my $session = $about->{session};
    if (!$session) {
        ($why) = Encode::decode("UTF-8", $errors) =~ /Error: (.*?)\s*\z/s if !$why;
        return { refused => $why || "Aside said nothing of this talk." };
    }
    my $context = $session->{contextWindow} || {};
    return {
        status => $session->{status} || "",
        failed => $why,
        used   => $context->{usedTokens},
        size   => $context->{totalTokens},
    };
}

sub run {
    my %aside = started(@_);
    my %from  = map { $aside{$_} => $_ } qw(out err);
    my %wrote = (out => "", err => "");
    my $open  = IO::Select->new(@aside{qw(out err)});
    while ($open->count) {
        for my $from ($open->can_read) {
            my $which = $from{$from};
            my $read = sysread $from, $wrote{$which}, 1 << 20, length $wrote{$which};
            next if !defined $read && $! == EINTR;
            $open->remove($from) if !$read;
        }
    }
    return (@wrote{qw(out err)}, exited_with($aside{pid}));
}

sub exited_with {
    my ($pid) = @_;
    while (waitpid($pid, 0) == -1 && $! == EINTR) {}
    return $?;
}

sub started {
    open my $nothing, "<", "/dev/null" or die "/dev/null: $!";
    my ($out, $err) = (undef, gensym);
    my $pid = eval { open3("<&" . fileno $nothing, $out, $err, $ASIDE, @_) } or die "$ASIDE does not start: $!\n";
    return (pid => $pid, out => $out, err => $err);
}

sub keep {
    mkdir $TALKS, 0700;
    open my $file, ">", "$TALKS/$turn->{talk}" or die "$TALKS: $!";
    print $file $turn->{session};
    close $file or die "$TALKS: $!";
    return 1;
}

sub session_of {
    my ($talk) = @_;
    refuse(-32602, "It gave this talk another name.") if $talk !~ /\A[0-9a-f]{32}\z/;
    open my $file, "<", "$TALKS/$talk" or return;
    return scalar <$file>;
}

sub update {
    my ($what, %said) = @_;
    my $update = { sessionUpdate => $what, %said };
    write_line(method => "session/update", params => { sessionId => $turn->{talk}, update => $update });
}

sub refuse {
    my ($code, $message) = @_;
    die { code => $code, message => $message };
}

sub write_line {
    my $line = $JSON->encode({ jsonrpc => "2.0", @_ }) . "\n";
    while (!$gone && length $line) {
        my $written = syswrite STDOUT, $line;
        next if !defined $written && $! == EINTR;
        if (!$written) {
            $gone = 1;
            return;
        }
        substr $line, 0, $written, "";
    }
}

1;
