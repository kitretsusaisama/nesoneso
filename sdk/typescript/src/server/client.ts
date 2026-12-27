import { CoreClient } from '../core/client';
import { normalizeTokens } from '../core/token';
import { AuthConfig, ClientMode } from '../types';

export class ServerClient extends CoreClient {
  constructor(config: AuthConfig) {
    if (!config.clientSecret) {
        throw new Error('ServerClient requires clientSecret');
    }
    super(config, ClientMode.Server);
  }

  // Server flow typically involves confidential client exchange or on-behalf-of
  async login(): Promise<void> {
      throw new Error('Interactive login not supported in ServerClient directly. Use handleCallback or exchange.');
  }

  async exchangeCode(code: string, redirectUri: string, codeVerifier?: string): Promise<void> {
      const body: Record<string, string> = {
          grant_type: 'authorization_code',
          code,
          client_id: this.config.clientId,
          client_secret: this.config.clientSecret,
          redirect_uri: redirectUri,
      };
      // PKCE is mandatory for authorization-code exchanges; forward the
      // browser verifier when the code originated in a PKCE login.
      if (codeVerifier) body.code_verifier = codeVerifier;
      const response = await fetch(`${this.config.baseUrl}/auth/token`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body)
    });

    if (!response.ok) throw new Error('Token exchange failed');
    const tokens = normalizeTokens(await response.json());
    await this.tokenManager.setTokens(tokens);
  }

  /** RFC 7662 token introspection using client authentication. */
  async introspect(token: string, tokenTypeHint?: string): Promise<any> {
      const basic = typeof btoa === 'function'
          ? btoa(`${this.config.clientId}:${this.config.clientSecret}`)
          : Buffer.from(`${this.config.clientId}:${this.config.clientSecret}`).toString('base64');
      const response = await fetch(`${this.config.baseUrl}/auth/introspect`, {
          method: 'POST',
          headers: {
              'Content-Type': 'application/json',
              Authorization: `Basic ${basic}`,
          },
          body: JSON.stringify({ token, token_type_hint: tokenTypeHint }),
      });
      if (!response.ok) throw new Error('Token introspection failed');
      return response.json();
  }

  async logout(): Promise<void> {
      await this.tokenManager.clearTokens();
  }
}

export class ServiceClient extends CoreClient {
    constructor(config: AuthConfig) {
        if (!config.clientSecret) throw new Error('ServiceClient requires clientSecret');
        super(config, ClientMode.Service);
    }

    async login(): Promise<void> {
        // Client Credentials Flow
        const response = await fetch(`${this.config.baseUrl}/auth/token`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
                grant_type: 'client_credentials',
                client_id: this.config.clientId,
                client_secret: this.config.clientSecret,
                scope: (this.config.scopes || []).join(' ')
            })
        });

        if (!response.ok) throw new Error('Client credentials flow failed');
        const tokens = normalizeTokens(await response.json());
        await this.tokenManager.setTokens(tokens);
    }

    async logout(): Promise<void> {
        await this.tokenManager.clearTokens();
    }
}
