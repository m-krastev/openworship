import { api } from '../api.js';

/** Planning Center Services: the connection, its plans, and syncing one into the service. */
export class Pco {
  // Planning Center Services modal
  open = $state(false);
  status = $state(null);
  appId = $state('');
  secret = $state('');
  types = $state([]);
  selectedType = $state('');
  plans = $state([]);
  busy = $state(false);
  msg = $state('');

  // Planning Center Services helpers
  /** File > Import > Planning Center: its tab in the library, or first the connection. */
  browse = () => {
    this.app.dialogs.openMenu = null;
    if (!this.status?.configured) return this.openDialog();
    if (this.app.layout.mode !== 'show' && !this.app.layout.showLibrary) this.app.layout.toggle('show_library');
    this.app.library.tab = 'pco';
  };

  openDialog = async () => {
    this.open = true;
    this.msg = '';
    this.status = await api.pcoStatus().catch(() => this.status);
    if (this.status?.configured) {
      await this.loadTypes();
    }
  };

  saveConfig = async () => {
    this.busy = true;
    this.msg = '';
    try {
      const res = await api.pcoSaveConfig(this.appId, this.secret);
      this.status = res.status;
      this.types = res.service_types || [];
      this.secret = '';
      if (this.types.length > 0) {
        this.selectedType = this.types[0].id;
        await this.loadPlans(this.selectedType);
      }
      this.msg = this.app.t('pco_connected_types').replace('{n}', String(this.types.length)) + this.#openlpNote(res.status);
    } catch (e) {
      this.msg = this.app.t('error_msg').replace('{msg}', e.message);
    } finally {
      this.busy = false;
    }
  };

  disconnect = async () => {
    this.status = await api.pcoDisconnect();
    if (this.app.library.tab === 'pco') this.app.library.tab = 'songs';
    this.types = [];
    this.plans = [];
    this.selectedType = '';
    this.msg = this.app.t('pco_disconnected') + this.#openlpNote(this.status);
  };

  // OpenLP's settings couldn't be changed (OpenWorship's own copy was).
  #openlpNote = (st) => {
    return st?.openlp_error ? ' ' + this.app.t('pco_openlp_write_failed').replace('{msg}', st.openlp_error) : '';
  };

  loadTypes = async () => {
    this.busy = true;
    try {
      this.types = await api.pcoServiceTypes();
      if (this.types.length > 0 && !this.selectedType) {
        this.selectedType = this.types[0].id;
      }
      if (this.selectedType) {
        await this.loadPlans(this.selectedType);
      }
    } catch (e) {
      this.msg = this.app.t('error_msg').replace('{msg}', e.message);
    } finally {
      this.busy = false;
    }
  };

  loadPlans = async (typeId) => {
    if (!typeId) return;
    this.busy = true;
    try {
      this.plans = await api.pcoPlans(typeId);
    } catch (e) {
      this.msg = this.app.t('error_msg').replace('{msg}', e.message);
    } finally {
      this.busy = false;
    }
  };

  sync = async (plan, replace = true) => {
    this.busy = true;
    this.msg = '';
    try {
      const res = await api.pcoSync(
        this.selectedType,
        plan.id,
        plan.title,
        plan.dates,
        replace
      );
      this.status = res.status;
      const r = res.report;
      this.msg = this.app.t('pco_synced')
        .replace('{total}', String(r.total_items))
        .replace('{songs}', String(r.matched_local_songs))
        .replace('{bibles}', String(r.matched_bibles))
        .replace('{pco}', String(r.imported_from_pco));
    } catch (e) {
      this.msg = this.app.t('pco_sync_error').replace('{msg}', e.message);
    } finally {
      this.busy = false;
    }
  };

  resync = async () => {
    this.busy = true;
    try {
      const res = await api.pcoResync();
      this.status = res.status;
    } catch (e) {
      alert(this.app.t('pco_error').replace('{msg}', e.message));
    } finally {
      this.busy = false;
    }
  };

  constructor(app) {
    this.app = app;
  }
}
