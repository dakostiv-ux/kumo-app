(function () {
	'use strict';

	var api = window.KumoPluginAPI;
	if (!api) return;

	var COLORS = [
		{ name: 'Blue', value: '#2563eb' },
		{ name: 'Purple', value: '#8b5cf6' },
		{ name: 'Red', value: '#ef4444' },
		{ name: 'Emerald', value: '#10b981' },
		{ name: 'Graphite', value: '#64748b' },
		{ name: 'Orange', value: '#f97316' },
		{ name: 'Pink', value: '#ec4899' },
		{ name: 'Cyan', value: '#06b6d4' },
	];

	var current = '#2563eb';

	function el(tag, className, text) {
		var node = document.createElement(tag);
		if (className) node.className = className;
		if (text !== undefined) node.textContent = text;
		return node;
	}

	function render() {
		document.body.innerHTML = '';
		var root = el('div', 'cc-root');
		document.body.appendChild(root);

		root.appendChild(el('h2', null, 'Accent color'));

		var swatches = el('div', 'cc-swatches');
		COLORS.forEach(function (color) {
			var swatch = el('div', 'cc-swatch' + (color.value === current ? ' active' : ''));
			swatch.style.background = color.value;
			swatch.title = color.name;
			swatch.addEventListener('click', function () {
				current = color.value;
				api.ui.setAccentColor(color.value);
				api.ui.notify({
					title: 'Color Changer',
					text: 'Accent color set to ' + color.name + ' (' + color.value + ').',
					type: 'success',
				});
				render();
			});
			swatches.appendChild(swatch);
		});
		root.appendChild(swatches);
		root.appendChild(
			el('p', 'cc-status', 'Current accent: ' + current),
		);
	}

	api.whenReady().then(function () {
		render();

		api.ui.registerTab({ id: 'main', title: 'Color Changer' });
		api.ui.registerWidget({
			id: 'picker',
			title: 'Accent color picker',
			description: 'Click a color to repaint the launcher',
		});
		api.ui.registerButton({ id: 'random', label: 'Random color' });
	});
})();
