// Guided Save page: a save of the community (Save DB of GarlicSaves), or a
// file of the player, in place of a save of the PS5. Connect, choose, upload:
// the original save is always downloaded first.
//
// The worker of Settings makes the keys and signs the save: GarlicSaves, or a
// jailbroken PS5 of the player. With the second one, nothing goes to
// GarlicSaves until the player asks for the community saves.
(function (root) {
  'use strict';
  const uiText = (source, ...values) => (root.GarlicI18n ? root.GarlicI18n.t(source, ...values)
    : Array.isArray(source) ? source.reduce((text, part, index) => text + part + (index < values.length ? values[index] : ''), '') : source);

  const RUNNING = ['browsing', 'backing', 'finishing', 'preparing', 'uploading'];
  const CHOOSING = ['games', 'catalog', 'matches'];
  const linked = accountId => /^(?!0+$)[0-9a-f]{16}$/i.test(accountId || '');
  const same = (a, b) => String(a).toLowerCase() === String(b).toLowerCase();

  function create({ document, api, actions }) {
    const $ = id => document.getElementById(id);
    let phase: string = 'setup';
    let session = null, entries = [], users = [], selected = null, choice = null;
    let matches = [], generation = 0, downloaded = false, message = '';
    let available = new Set(), showAll = false, checking = false, incomplete = false, choosing = false, community = false;
    // Asked again after each wait: a cancel changes it.
    const at = name => phase === name;
    const running = () => RUNNING.includes(phase);
    const ownsTransfer = () => Boolean(session) && !['complete', 'error'].includes(phase);
    const local = () => actions.worker().useRemoteOracle === false;
    // The local worker needs no GarlicSaves account.
    const allowed = () => actions.authorized() || local();
    const userName = user => (root.YouTubeMode?.enabled ? '' : user?.name) || uiText('PS5 user');

    // Function = Games
    // Only the saves with a PSN account: the replacement is signed for it.
    function games() {
      return entries.filter(entry => entry.kind === 'save' && /^(?:PPSA|CUSA)\d{5}$/i.test(entry.title || '')
        && users.some(user => same(user.id, entry.owner) && linked(user.accountId)));
    }

    function choiceButton(label, detail, action, active = false) {
      const row = document.createElement('button');
      row.type = 'button';
      row.className = 'guided-choice';
      row.classList.toggle('selected', active);
      row.setAttribute('aria-pressed', String(active));
      const name = document.createElement('strong');
      name.textContent = label;
      const description = document.createElement('span');
      description.textContent = detail;
      row.append(name, description);
      row.addEventListener('click', action);
      return row;
    }

    // ---- Page ----

    // Where the save goes, before anything is sent.
    function renderWorker() {
      const host = root.YouTubeMode?.enabled ? '' : actions.worker().oracleHost;
      $('guidedWorker').classList.toggle('local', local());
      $('guidedWorkerName').textContent = !local() ? uiText('Processed by GarlicSaves')
        : host ? uiText`Processed on your network, by the jailbroken PS5 ${host}` : uiText('Processed on your network, by your jailbroken PS5');
      $('guidedWorkerHint').textContent = local()
        ? uiText('It makes the transfer keys, then decrypts and signs the replacement. Your saves and account IDs are not sent to GarlicSaves.')
        : uiText('It receives the save to import and the PSN account ID, to sign the replacement and make the transfer keys. To keep everything on your network, turn off “Use remote oracle” in Settings and use a jailbroken PS5.');
      $('guidedWorkerSettings').hidden = ownsTransfer();
      $('guidedCommunity').hidden = !session || !local() || community || !games().length;
      $('guidedCommunityBtn').textContent = actions.authorized() ? uiText('Look for community saves') : uiText('Sign in to GarlicSaves');
      $('guidedCommunityBtn').disabled = actions.busy() || choosing;
    }

    function renderConsoles() {
      const consoles = actions.consoles().filter(console => console.type === 'PS5');
      const target = actions.target();
      $('guidedConsoles').replaceChildren(...consoles.map(console => {
        const paired = console.pairing === 'paired';
        const state = paired ? uiText('Paired') : console.pairing === 'checking' ? uiText('Checking pairing…') : uiText('Pairing required');
        const row = choiceButton((root.YouTubeMode?.enabled ? '' : console.name) || uiText('PS5 console'), state,
          () => actions.select(console), console.host === target?.host);
        row.classList.toggle('guided-paired', paired);
        row.disabled = actions.busy();
        return row;
      }));
      $('guidedEmptyConsoles').hidden = consoles.length > 0;
      $('guidedPair').hidden = !consoles.length;
      $('guidedPair').disabled = !target || actions.busy() || target.pairing === 'checking';
      $('guidedPair').textContent = target?.pairing === 'paired' ? uiText('Read games from PS5') : uiText('Pair PS5');
    }

    function renderGames() {
      const all = games();
      const matched = entry => available.has(entry.title.toUpperCase());
      // Without the community saves, only an import can replace a save.
      const every = showAll || !community;
      const visible = every ? [...all].sort((a, b) => Number(matched(b)) - Number(matched(a))) : all.filter(matched);
      $('guidedGameList').replaceChildren(...visible.map(entry => {
        const user = users.find(user => same(user.id, entry.owner));
        const name = entry.name || entry.title;
        const game = choiceButton(name, `${entry.title} · ${userName(user)}`, () => selectGame(entry, user), selected?.entry.id === entry.id);
        game.disabled = !matched(entry) || choosing;
        game.classList.toggle('fixed', !community);
        const own = document.createElement('button');
        own.type = 'button';
        own.textContent = uiText('Import my own save');
        own.disabled = choosing;
        own.setAttribute('aria-label', uiText`Import my own save for ${name}`);
        own.addEventListener('click', () => void selectImport(entry, user));
        const row = document.createElement('div');
        row.className = 'guided-game-row';
        row.append(game, own);
        return row;
      }));
      $('guidedShowAll').hidden = !all.length || !community;
      $('guidedShowAll').textContent = showAll ? uiText('Show Save DB matches only') : uiText('Show all games');
      $('guidedShowAll').setAttribute('aria-pressed', String(showAll));
      $('guidedEmptyGames').hidden = visible.length > 0;
      $('guidedEmptyGames').textContent = !all.length ? uiText('No saved games with a linked PSN account were found.')
        : checking ? uiText('Checking which games have community saves…')
          : incomplete ? uiText('Some Save DB matches could not be checked. Show all games to import your own save.')
            : uiText('No games have a Save DB match. Show all games to import your own save.');
    }

    function renderMatches() {
      $('guidedImportNotice').hidden = !choice?.inputs;
      $('guidedImportNotice').textContent = local() ? uiText('Your jailbroken PS5 will process your file and resign it for this PS5 user.')
        : uiText('GarlicSaves will process your file and resign it for this PS5 user.');
      $('guidedGameTitle').textContent = selected ? `${selected.entry.name || selected.entry.title} · ${selected.entry.title}` : '';
      $('guidedMatchList').replaceChildren(...matches.map(entry => choiceButton(entry.title,
        [entry.description || uiText('Community save'), uiText`${entry.score} points`].join(' · '), () => { choice = entry; render(); }, choice?.id === entry.id)));
      $('guidedEmptyMatches').hidden = phase !== 'matches' || matches.length > 0 || Boolean(choice?.inputs);
      $('guidedBackup').disabled = !choice || phase !== 'matches' || actions.busy();
    }

    function render() {
      const step = !session || phase === 'browsing' ? 'Connect' : ['ready', 'uploading', 'complete'].includes(phase) ? 'Upload' : 'Choose';
      for (const name of ['Connect', 'Choose', 'Upload']) $(`guidedStep${name}`).setAttribute('aria-current', name === step ? 'step' : 'false');
      $('guidedAuth').hidden = allowed();
      $('guidedConsole').hidden = !allowed() || Boolean(session);
      $('guidedSignin').disabled = $('guidedFind').disabled = actions.busy();
      $('guidedGames').hidden = !session || !CHOOSING.includes(phase);
      $('guidedMatches').hidden = !['catalog', 'matches'].includes(phase);
      renderWorker();
      renderConsoles();
      renderGames();
      renderMatches();
      $('guidedReady').hidden = !['ready', 'uploading', 'complete'].includes(phase);
      $('guidedUpload').disabled = phase !== 'ready' || actions.busy();
      $('guidedUpload').hidden = phase === 'complete';
      $('guidedReadyHeading').textContent = phase === 'complete' ? uiText('Replacement sent') : uiText('Replacement ready');
      $('guidedBackupLocation').hidden = !downloaded;
      $('guidedReset').hidden = !session || running();
      $('guidedCancel').hidden = !ownsTransfer() || !running();
      $('guidedStatus').textContent = message;
    }

    function show(next, text) {
      phase = next;
      message = text;
      render();
    }

    function fail(error) {
      const reason = uiText(String(error?.message || error || 'Transfer failed.'));
      show(session ? 'error' : 'setup', uiText`Stopped: ${reason} Any completed backup is kept.`);
    }

    // ---- Connect ----

    async function readGames() {
      if (!allowed() || actions.busy() || session || phase !== 'setup') return;
      const target = actions.target();
      if (!target) return;
      if (target.pairing !== 'paired') {
        await actions.pair(target);
        render();
        return;
      }
      show('browsing', uiText('Connecting to PS5 and reading your games…'));
      try {
        session = await api.guidedBegin(target.hostId);
        if (!await actions.browse(session)) throw new Error('Could not open the PS5 download session.');
      } catch (error) { fail(error); }
    }

    // ---- Choose ----

    async function selectGame(entry, user) {
      if (!CHOOSING.includes(phase) || choosing) return;
      const request = ++generation;
      selected = { entry, user };
      choice = null;
      matches = [];
      show('catalog', uiText('Finding matching community saves…'));
      try {
        const result = await api.guidedCatalog(entry.title);
        if (request !== generation) return;
        matches = result;
        show('matches', matches.length ? uiText('Choose a community save to replace your original save.')
          : uiText('There are no community saves for this exact game ID.'));
      } catch (error) {
        if (request === generation) show('games', uiText(error.message));
      }
    }

    async function checkMatches() {
      const current = session;
      community = true;
      checking = true;
      render();
      let result;
      try { result = await api.guidedAvailableTitles(games().map(entry => entry.title)); } catch { result = { titles: [...available], incomplete: true }; }
      if (session !== current) return;
      available = new Set(result.titles);
      incomplete = result.incomplete;
      checking = false;
      render();
    }

    /** Only on request with a local worker: the page says what is sent. */
    async function lookForCommunity() {
      if (!session || community || actions.busy()) return;
      if (!actions.authorized()) { actions.signIn(); return; }
      showAll = true;
      await checkMatches();
    }

    async function selectImport(entry, user) {
      if (!CHOOSING.includes(phase) || choosing) return;
      const current = session;
      choosing = true;
      render();
      try {
        const inputs = await actions.chooseImport();
        if (session !== current || !CHOOSING.includes(phase) || !inputs?.length) return;
        generation++;
        selected = { entry, user };
        choice = { inputs };
        matches = [];
        phase = 'matches';
        message = uiText('Your local save is selected. Back up the original to prepare the import.');
      } catch (error) {
        if (session === current) message = uiText(error.message);
      } finally {
        choosing = false;
        render();
      }
    }

    // ---- Back up and prepare ----

    async function backup() {
      if (!choice || phase !== 'matches' || actions.busy()) return;
      downloaded = false;
      show('backing', uiText('Downloading your original save into a separate backup folder…'));
      try { if (!await actions.download([selected.entry.id])) throw new Error('Could not start the original save backup.'); } catch (error) { fail(error); }
    }

    async function finishBackup() {
      if (phase !== 'backing' || !downloaded) return;
      phase = 'finishing';
      render();
      try {
        const entry = entries.find(entry => entry.id === selected.entry.id);
        if (!entry?.libraryEntryId) throw new Error('A complete original save backup could not be verified.');
        await api.guidedBackup(session.id, { libraryEntryId: entry.libraryEntryId, titleId: entry.title,
          userId: String(selected.user.id).toLowerCase(), accountId: selected.user.accountId });
        message = uiText('Backup verified. Closing the PS5 download session…');
        render();
        await actions.finish();
      } catch (error) { fail(error); }
    }

    async function prepare() {
      if (phase !== 'finishing') return;
      show('preparing', choice.inputs ? uiText('Verifying and resigning your imported save…')
        : uiText('Downloading and resigning the community save for your PS5 account…'));
      try {
        const { slotCount } = await api.guidedPrepare(session.id, choice.id, choice.inputs, actions.worker());
        if (at('preparing')) show('ready', uiText`${slotCount} save slot(s) ready for your PS5 account. Other slots will be restored from your backup.`);
      } catch (error) { if (at('preparing')) fail(error); }
    }

    // ---- Upload ----

    async function upload() {
      if (phase !== 'ready' || actions.busy()) return;
      if (!await actions.confirm(uiText('The upload includes the replacement slots and keeps the other slots from your backup. Continue? The PS5 may require deleting the existing saved data for this game before importing.'))) return;
      if (phase !== 'ready' || actions.busy()) return;
      show('uploading', uiText('Follow the on-screen PS5 upload instructions…'));
      try { await actions.upload(session.id); } catch (error) { fail(error); }
    }

    // ---- Events of the transfer ----

    function handle(event) {
      if (!session) {
        if (event.type === 'paired') render();
        return;
      }
      if (event.type === 'entries' && ['browsing', 'backing'].includes(phase)) {
        entries = event.entries || [];
        users = event.users || users;
      }
      if (event.type === 'ready') {
        if (phase === 'browsing') {
          users = event.users || users;
          phase = 'games';
          message = '';
          if (local()) render(); else void checkMatches();
        } else if (phase === 'backing' && downloaded) void finishBackup();
      }
      if (event.type === 'downloaded' && phase === 'backing' && event.entryIds?.includes(selected.entry.id)) downloaded = true;
      if (event.type === 'done' && phase === 'finishing') void prepare();
      else if (event.type === 'done' && phase === 'uploading') show('complete', uiText('Replacement sent to your PS5. Keep your original backup.'));
      const stopped = ['error', 'canceled'].includes(event.type) || event.type === 'status' && event.message === 'Transfer stopped.';
      if (stopped && (running() || CHOOSING.includes(phase))) fail(event.message);
    }

    /** The steps of the preparation, at GarlicSaves or on the local worker. */
    function status(event) {
      if (phase === 'preparing' && ['status', 'error'].includes(event.type) && event.message) show(phase, uiText(event.message));
    }

    async function cancel() {
      const preparing = phase === 'preparing';
      generation++;
      fail(uiText('Canceled.'));
      if (preparing) await actions.cancelPrepare(); else await actions.cancel();
    }

    async function reset() {
      if (running()) return;
      if (actions.sessionOpen()) await actions.cancel();
      generation++;
      session = selected = choice = null;
      entries = []; users = []; matches = [];
      available = new Set();
      showAll = checking = incomplete = downloaded = community = false;
      show('setup', '');
    }

    for (const [id, action] of Object.entries({
      guidedSignin: actions.signIn, guidedFind: actions.discover, guidedPair: () => void readGames(), guidedBackup: () => void backup(),
      guidedUpload: () => void upload(), guidedReset: () => void reset(), guidedCancel: () => void cancel(),
      guidedShowAll: () => { showAll = !showAll; render(); },
      guidedCommunityBtn: () => void lookForCommunity(), guidedWorkerSettings: actions.openWorkerSettings,
      guidedBackupLocation: () => { if (session) actions.openBackup(session.root); },
    })) $(id).addEventListener('click', action);
    return { render, handle, ownsTransfer, status };
  }

  if (typeof module === 'object' && module.exports) module.exports = { create };
  else root.GarlicGuidedMode = { create };
})(typeof window !== 'undefined' ? window : globalThis);
