(function () {
	'use strict';

	var api = window.KumoPluginAPI;
	if (!api) return;

	function el(tag, className, text) {
		var node = document.createElement(tag);
		if (className) node.className = className;
		if (text !== undefined) node.textContent = text;
		return node;
	}

	function render(init) {
		document.body.innerHTML = '';
		var root = el('div', 'hello-root');
		document.body.appendChild(root);

		var manifest = init.manifest || {};
		root.appendChild(el('h2', null, 'Hello from ' + (manifest.name || 'plugin') + '!'));
		root.appendChild(el('p', null, manifest.description || ''));
		root.appendChild(
			el('p', null, 'Surface: ' + (init.surface || 'unknown')),
		);

		var button = el('button', null, 'Increment counter');
		var counter = el('p', null, 'Counter: loading…');
		root.appendChild(counter);
		root.appendChild(button);

		api.storage.get('counter').then(function (value) {
			var count = typeof value === 'number' ? value : 0;
			counter.textContent = 'Counter: ' + count;
			button.addEventListener('click', function () {
				count += 1;
				counter.textContent = 'Counter: ' + count;
				api.storage.set('counter', count);
			});
		});

		api.launcher.getInfo().then(function (info) {
			root.appendChild(
				el('p', null, 'Kumo app ' + info.version + ' on ' + info.platform),
			);
		});
	}

	api.whenReady().then(function (init) {
		render(init);

		// Contributed UI surfaces. The host deduplicates these across the
		// per-surface iframes this plugin runs in.
		api.ui.registerTab({ id: 'main', title: 'Hello World' });
		api.ui.registerWidget({
			id: 'status',
			title: 'Hello World status',
			description: 'Persistent counter and launcher info',
		});
		api.ui.registerButton({ id: 'say-hi', label: 'Say hi' });

		if (typeof init.surface === 'string' && init.surface.indexOf('tab:') === 0) {
			api.ui.notify({
				title: 'Hello World',
				text: 'Plugin loaded successfully.',
				type: 'success',
			});
		}
	});
})();
